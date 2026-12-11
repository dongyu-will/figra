#![forbid(unsafe_code)]

use figra_mcp::serve_stdio;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!(
            "figra-mcp — Stdio MCP Server for Figra math diagrams\n\
             \n\
             Speaks newline-delimited JSON-RPC 2.0 (MCP) over stdin/stdout.\n\
             Tools: figra_compile, figra_audit, figra_render_svg, figra_dsl_spec"
        );
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("figra-mcp {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let out = std::io::BufWriter::new(stdout.lock());
    let _ = serve_stdio(stdin.lock(), out);

    ExitCode::SUCCESS
}
