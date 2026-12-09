#![forbid(unsafe_code)]

use figra_cli::{evaluate_dsl_item, evaluate_jsonl};
use figra_core::QualityStatus;
use std::io::{Read, Write};
use std::process::ExitCode;

fn print_usage() {
    eprintln!(
        "figra-cli — Headless Figra DSL audit & benchmark evaluator\n\
         \n\
         USAGE:\n\
           figra-cli audit <path.figra | -> [--json]\n\
           figra-cli eval <path.jsonl> [--out <out.jsonl>] [--summary-json] [--strict]"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "audit" => cmd_audit(&args[1..]),
        "eval" => cmd_eval(&args[1..]),
        other => {
            eprintln!("unknown subcommand `{other}`");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn cmd_audit(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("missing <path.figra | ->");
        return ExitCode::from(2);
    };
    let as_json = args.iter().any(|a| a == "--json");
    let source = if path == "-" {
        let mut buf = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
            eprintln!("failed to read stdin: {e}");
            return ExitCode::from(2);
        }
        buf
    } else {
        match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("failed to read `{path}`: {e}");
                return ExitCode::from(2);
            }
        }
    };

    let report = evaluate_dsl_item(path, None, &source);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "id={} compile_ok={} runtime_ok={} quality={:?}",
            report.id, report.compile_ok, report.runtime_ok, report.quality_status
        );
        if let Some(prompt) = &report.self_correction_prompt {
            println!("{prompt}");
        }
    }

    if report.compile_ok && report.runtime_ok && report.quality_status != Some(QualityStatus::Fail)
    {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn cmd_eval(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("missing <path.jsonl>");
        return ExitCode::from(2);
    };
    let mut out_path: Option<&str> = None;
    let mut summary_json = false;
    let mut strict = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    eprintln!("expected file path after `--out`");
                    return ExitCode::from(2);
                };
                out_path = Some(p.as_str());
            }
            "--summary-json" => summary_json = true,
            "--strict" => strict = true,
            other => {
                eprintln!("unknown option `{other}`");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    let (reports, summary) = match evaluate_jsonl(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };

    if let Some(out) = out_path {
        let mut f = match std::fs::File::create(out) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("failed to create `{out}`: {e}");
                return ExitCode::from(2);
            }
        };
        for r in &reports {
            if let Err(e) = writeln!(f, "{}", serde_json::to_string(r).unwrap()) {
                eprintln!("failed to write `{out}`: {e}");
                return ExitCode::from(2);
            }
        }
    }

    if summary_json {
        println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    } else {
        println!(
            "total={} compile_ok={} compile_fail={} runtime_err={} pass={} warn={} fail={}",
            summary.total,
            summary.compile_ok,
            summary.compile_fail,
            summary.runtime_err,
            summary.quality_pass,
            summary.quality_warn,
            summary.quality_fail
        );
        if !summary.top_compile_errors.is_empty() {
            println!("top_compile_errors: {:?}", summary.top_compile_errors);
        }
        if !summary.top_quality_issues.is_empty() {
            println!("top_quality_issues: {:?}", summary.top_quality_issues);
        }
    }

    if strict && (summary.compile_fail > 0 || summary.runtime_err > 0 || summary.quality_fail > 0) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
