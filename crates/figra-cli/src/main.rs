#![forbid(unsafe_code)]

use figra_cli::{
    RenderTarget, SemanticCheck, evaluate_dsl_item_with_checks, evaluate_jsonl,
    render_source_steps_to_svgs, render_source_to_svg_with_target,
};
use figra_core::QualityStatus;
use figra_scene::{MAX_SCENE_JSON_BYTES, MAX_STEPS, ThemeMode};
use figra_svg::{LabelVisibility, SvgLabelMode, SvgOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

fn print_usage() {
    eprintln!(
        "figra-cli — Headless Figra DSL audit, SVG render & benchmark evaluator\n\
         \n\
         USAGE:\n\
           figra-cli audit <path.figra | -> [--json] [--semantic-checks-json <json>] [--semantic-checks-file <path>]\n\
           figra-cli eval <path.jsonl> [--out <out.jsonl>] [--summary-json] [--strict]\n\
           figra-cli render <input.figra | input.json | -> [-o <out.svg> | --out-dir <dir>] [--step <n> | --storyboard] [--steps <list>] [--cols <1..6>] [--theme light|dark] [--labels all|axes|none] [--transparent] [--title <text>] [--xml-header] [--raw-latex] [--strict]"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_usage();
        return ExitCode::SUCCESS;
    }
    if args[0] == "-V" || args[0] == "--version" {
        println!("figra-cli {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "audit" => cmd_audit(&args[1..]),
        "eval" => cmd_eval(&args[1..]),
        "render" => cmd_render(&args[1..]),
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
    let mut as_json = false;
    let mut checks_json: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--semantic-checks-json" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    eprintln!("expected JSON array after `--semantic-checks-json`");
                    return ExitCode::from(2);
                };
                checks_json = Some(raw.clone());
            }
            "--semantic-checks-file" => {
                i += 1;
                let Some(file_path) = args.get(i) else {
                    eprintln!("expected file path after `--semantic-checks-file`");
                    return ExitCode::from(2);
                };
                match std::fs::read_to_string(file_path) {
                    Ok(raw) => checks_json = Some(raw),
                    Err(e) => {
                        eprintln!("failed to read semantic checks file `{file_path}`: {e}");
                        return ExitCode::from(2);
                    }
                }
            }
            other => {
                eprintln!("unknown option `{other}`");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let checks: Option<Vec<SemanticCheck>> = match checks_json {
        Some(raw) => match serde_json::from_str(&raw) {
            Ok(parsed) => Some(parsed),
            Err(e) => {
                eprintln!("invalid semantic checks JSON: {e}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };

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

    let report = evaluate_dsl_item_with_checks(path, None, &source, checks.as_deref());
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        let sem_str = report
            .semantic
            .as_ref()
            .map(|s| format!(" semantic={}/{}", s.passed_count, s.total))
            .unwrap_or_default();
        println!(
            "id={} compile_ok={} runtime_ok={} quality={:?}{}",
            report.id, report.compile_ok, report.runtime_ok, report.quality_status, sem_str
        );
        if let Some(prompt) = &report.self_correction_prompt {
            println!("{prompt}");
        }
    }

    let semantic_ok = report.semantic.as_ref().is_none_or(|s| s.passed);
    if report.compile_ok
        && report.runtime_ok
        && report.quality_status != Some(QualityStatus::Fail)
        && semantic_ok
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

fn read_bounded_utf8<R: Read>(reader: R, max_bytes: usize) -> Result<String, String> {
    let mut buf = Vec::new();
    reader
        .take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read input: {e}"))?;
    if buf.len() > max_bytes {
        return Err(format!(
            "resource limit exceeded: input size exceeds limit ({max_bytes} bytes)"
        ));
    }
    String::from_utf8(buf).map_err(|e| format!("input is not valid UTF-8: {e}"))
}

fn parse_steps_list(raw: &str) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for seg in raw.split(',') {
        let t = seg.trim();
        if t.is_empty() {
            continue;
        }
        if let Some((a_str, b_str)) = t.split_once("..") {
            let a = a_str
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("invalid step `{a_str}` in `--steps`"))?;
            let b = b_str
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("invalid step `{b_str}` in `--steps`"))?;
            if a == 0 || b == 0 || a > b || b > MAX_STEPS as u32 {
                return Err(format!(
                    "invalid step range `{t}` (expected 1 <= a <= b <= {MAX_STEPS})"
                ));
            }
            out.extend(a..=b);
        } else {
            let s = t
                .parse::<u32>()
                .map_err(|_| format!("invalid step `{t}` in `--steps`"))?;
            if s == 0 || s > MAX_STEPS as u32 {
                return Err(format!(
                    "step `{s}` out of range (expected 1..={MAX_STEPS})"
                ));
            }
            out.push(s);
        }
    }
    if out.is_empty() {
        return Err("`--steps` requires at least one step number".to_owned());
    }
    Ok(out)
}

fn cmd_render(args: &[String]) -> ExitCode {
    let Some(input_path) = args.first() else {
        eprintln!("missing <input.figra | input.json | ->");
        return ExitCode::from(2);
    };

    let mut out_path: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut step_num: Option<u32> = None;
    let mut storyboard = false;
    let mut steps_list: Option<Vec<u32>> = None;
    let mut cols: Option<usize> = None;
    let mut theme: Option<ThemeMode> = None;
    let mut strict = false;
    let mut svg_options = SvgOptions::default();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    eprintln!("expected file path after `{}`", args[i - 1]);
                    return ExitCode::from(2);
                };
                out_path = Some(p.clone());
            }
            "--out-dir" => {
                i += 1;
                let Some(d) = args.get(i) else {
                    eprintln!("expected directory path after `--out-dir`");
                    return ExitCode::from(2);
                };
                out_dir = Some(d.clone());
            }
            "--step" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    eprintln!("expected step number after `--step`");
                    return ExitCode::from(2);
                };
                match raw.parse::<u32>() {
                    Ok(s) if (1..=MAX_STEPS as u32).contains(&s) => step_num = Some(s),
                    _ => {
                        eprintln!("invalid step `{raw}` (expected integer in 1..={MAX_STEPS})");
                        return ExitCode::from(2);
                    }
                }
            }
            "--storyboard" => storyboard = true,
            "--steps" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    eprintln!("expected comma-separated steps after `--steps`");
                    return ExitCode::from(2);
                };
                match parse_steps_list(raw) {
                    Ok(v) => steps_list = Some(v),
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::from(2);
                    }
                }
            }
            "--cols" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    eprintln!("expected column count after `--cols`");
                    return ExitCode::from(2);
                };
                match raw.parse::<usize>() {
                    Ok(c) if (1..=6).contains(&c) => cols = Some(c),
                    _ => {
                        eprintln!("invalid `--cols` value `{raw}` (expected 1..=6)");
                        return ExitCode::from(2);
                    }
                }
            }
            "--theme" => {
                i += 1;
                let Some(t) = args.get(i) else {
                    eprintln!("expected `light` or `dark` after `--theme`");
                    return ExitCode::from(2);
                };
                theme = match t.as_str() {
                    "light" => Some(ThemeMode::Light),
                    "dark" => Some(ThemeMode::Dark),
                    other => {
                        eprintln!("unknown theme `{other}` (expected `light` or `dark`)");
                        return ExitCode::from(2);
                    }
                };
            }
            "--transparent" => svg_options.background = false,
            "--labels" => {
                i += 1;
                let Some(mode) = args.get(i) else {
                    eprintln!("expected `all`, `axes`, or `none` after `--labels`");
                    return ExitCode::from(2);
                };
                svg_options.labels = match mode.as_str() {
                    "all" => LabelVisibility::All,
                    "axes" => LabelVisibility::Axes,
                    "none" | "off" => LabelVisibility::None,
                    other => {
                        eprintln!(
                            "unknown labels visibility `{other}` (expected `all`, `axes`, or `none`)"
                        );
                        return ExitCode::from(2);
                    }
                };
            }
            "--title" => {
                i += 1;
                let Some(t) = args.get(i) else {
                    eprintln!("expected text after `--title`");
                    return ExitCode::from(2);
                };
                svg_options.title = Some(t.clone());
            }
            "--xml-header" => svg_options.include_xml_header = true,
            "--raw-latex" => svg_options.label_mode = SvgLabelMode::RawLatex,
            "--strict" => strict = true,
            other => {
                eprintln!("unknown option `{other}`");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    if step_num.is_some() && storyboard {
        eprintln!("`--step` and `--storyboard` cannot be combined");
        return ExitCode::from(2);
    }
    if step_num.is_some() && (out_dir.is_some() || steps_list.is_some() || cols.is_some()) {
        eprintln!("`--step` cannot be combined with `--out-dir`, `--steps`, or `--cols`");
        return ExitCode::from(2);
    }
    if cols.is_some() && !storyboard {
        eprintln!("`--cols` requires `--storyboard`");
        return ExitCode::from(2);
    }
    if out_dir.is_some() && (out_path.is_some() || storyboard) {
        eprintln!("`--out-dir` cannot be combined with `-o/--out` or `--storyboard`");
        return ExitCode::from(2);
    }
    if steps_list.is_some() && !storyboard && out_dir.is_none() {
        eprintln!("`--steps` requires `--storyboard` or `--out-dir`");
        return ExitCode::from(2);
    }

    let source = if input_path == "-" {
        match read_bounded_utf8(std::io::stdin(), MAX_SCENE_JSON_BYTES) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(if e.contains("resource limit exceeded") {
                    1
                } else {
                    2
                });
            }
        }
    } else {
        let file = match std::fs::File::open(input_path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("failed to read `{input_path}`: {e}");
                return ExitCode::from(2);
            }
        };
        match read_bounded_utf8(file, MAX_SCENE_JSON_BYTES) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(if e.contains("resource limit exceeded") {
                    1
                } else {
                    2
                });
            }
        }
    };

    let is_json = input_path.ends_with(".json") || source.trim_start().starts_with('{');

    if let Some(dir) = out_dir {
        let frames = match render_source_steps_to_svgs(
            &source,
            is_json,
            theme,
            &svg_options,
            steps_list.as_deref(),
        ) {
            Ok(f) => f,
            Err(err) => {
                eprintln!("{err}");
                return ExitCode::from(1);
            }
        };
        if strict {
            let mut failed = false;
            for (_, frame) in &frames {
                if frame.quality.status == QualityStatus::Fail {
                    failed = true;
                    if let Some(prompt) = &frame.self_correction_prompt {
                        eprintln!("{prompt}");
                    }
                }
            }
            if failed {
                return ExitCode::from(1);
            }
        }
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("failed to create directory `{dir}`: {e}");
            return ExitCode::from(2);
        }
        for (step, frame) in frames {
            let file_path = Path::new(&dir).join(format!("step-{step}.svg"));
            if let Err(e) = std::fs::write(&file_path, &frame.svg) {
                eprintln!("failed to write `{}`: {e}", file_path.display());
                return ExitCode::from(2);
            }
        }
        return ExitCode::SUCCESS;
    }

    let target = if let Some(step) = step_num {
        RenderTarget::Step(step)
    } else if storyboard {
        RenderTarget::Storyboard {
            steps: steps_list,
            columns: cols,
        }
    } else {
        RenderTarget::Final
    };

    let result =
        match render_source_to_svg_with_target(&source, is_json, theme, &svg_options, &target) {
            Ok(r) => r,
            Err(err) => {
                eprintln!("{err}");
                return ExitCode::from(1);
            }
        };

    if strict && result.quality.status == QualityStatus::Fail {
        if let Some(prompt) = &result.self_correction_prompt {
            eprintln!("{prompt}");
        }
        return ExitCode::from(1);
    }

    if let Some(out) = out_path {
        if let Some(parent) = Path::new(&out).parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            eprintln!("failed to create directory `{}`: {e}", parent.display());
            return ExitCode::from(2);
        }
        if let Err(e) = std::fs::write(&out, &result.svg) {
            eprintln!("failed to write `{out}`: {e}");
            return ExitCode::from(2);
        }
    } else if let Err(e) = std::io::stdout().write_all(result.svg.as_bytes()) {
        eprintln!("failed to write stdout: {e}");
        return ExitCode::from(2);
    }

    ExitCode::SUCCESS
}
