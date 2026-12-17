use forma_compiler::checker::{format_diagnostic, Severity};
use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: forma-check <file.forma> [--emit-rs]");
        process::exit(2);
    }

    let emit_rs = args.iter().any(|a| a == "--emit-rs");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();

    let mut had_errors = false;

    for path in files {
        let src = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{path}`: {e}");
                had_errors = true;
                continue;
            }
        };

        match forma_compiler::check_source(path, &src) {
            Ok(diags) => {
                let mut file_errors = 0usize;
                let mut file_warnings = 0usize;
                for d in &diags {
                    eprint!("{}", format_diagnostic(path, &src, d));
                    match d.severity {
                        Severity::Error => file_errors += 1,
                        Severity::Warning => file_warnings += 1,
                    }
                }
                if file_errors > 0 {
                    had_errors = true;
                    eprintln!("✗ {path}: {file_errors} error(s), {file_warnings} warning(s)");
                } else {
                    eprintln!("✓ {path}: ok ({file_warnings} warning(s))");
                    if emit_rs {
                        let stem = std::path::Path::new(path)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Component");
                        if let Ok(out) = forma_compiler::compile_source(stem, path, &src) {
                            println!("// --- Generated Rust for {path} ---");
                            println!("{}", out.rust_code);
                        }
                    }
                }
            }
            Err(parse_err) => {
                eprint!("{parse_err}");
                had_errors = true;
            }
        }
    }

    if had_errors {
        process::exit(1);
    }
}
