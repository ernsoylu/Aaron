//! Aaron headless CLI — T10.
//!
//! Subcommands: validate, simulate, generate, test, report.
//! Requirements: ARN-HEAD-001.

use std::path::PathBuf;
use aaron_cli::{cmd_generate, cmd_report, cmd_simulate, cmd_test, cmd_validate};

fn usage() -> ! {
    eprintln!(
        r#"Aaron CLI v{ver}

USAGE:
    aaron <SUBCOMMAND> [OPTIONS] <project>

SUBCOMMANDS:
    validate  <project>                     Validate schema and model; exit 0/2
    simulate  <project> [--stop-time <T_us>] [--output <path>]
                                            Run MIL trace; exit 0/2
    generate  <project> [--cmake] [--output <dir>]
                                            Emit C bundle; exit 0/2
    test      --backend <native|mil> <project>
              [--output <result.json>] [--format json|junit|human]
                                            Compile+run tests; exit 0/1/2
    report    <result.json> [--format human|junit|json]
                                            Render stored results; exit 0

EXIT CODES:
    0   success (all assessed assertions pass, or no-error for validate/generate)
    1   assertion failure (at least one required assertion failed)
    2   invalid/incomplete (schema error, compile error, no cases, unavailable tool)
    Precedence: 2 over 1 over 0.
"#,
        ver = env!("CARGO_PKG_VERSION")
    );
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }

    let subcommand = args[0].as_str();
    let rest = &args[1..];

    let exit_code = match subcommand {
        "validate" => {
            let project = first_positional(rest).unwrap_or_else(|| usage());
            cmd_validate(&PathBuf::from(project))
        }

        "simulate" => {
            let project = first_positional(rest).unwrap_or_else(|| usage());
            let stop_time = get_flag_u64(rest, "--stop-time").unwrap_or(60_000);
            let output = get_flag_path(rest, "--output");
            cmd_simulate(
                &PathBuf::from(project),
                stop_time,
                output.as_deref(),
            )
        }

        "generate" => {
            let project = first_positional(rest).unwrap_or_else(|| usage());
            let cmake   = rest.contains(&"--cmake".to_string());
            let output  = get_flag_path(rest, "--output")
                .unwrap_or_else(|| PathBuf::from("out"));
            cmd_generate(&PathBuf::from(project), &output, cmake)
        }

        "test" => {
            let project = first_positional(rest).unwrap_or_else(|| usage());
            let backend = get_flag_str(rest, "--backend").unwrap_or_else(|| "native".to_string());
            let output  = get_flag_path(rest, "--output");
            let format  = get_flag_str(rest, "--format").unwrap_or_else(|| "json".to_string());
            cmd_test(
                &PathBuf::from(project),
                &backend,
                output.as_deref(),
                &format,
            )
        }

        "report" => {
            let result_file = first_positional(rest).unwrap_or_else(|| usage());
            let format = get_flag_str(rest, "--format").unwrap_or_else(|| "human".to_string());
            cmd_report(&PathBuf::from(result_file), &format)
        }

        other => {
            eprintln!("unknown subcommand: {other}");
            usage();
        }
    };

    std::process::exit(exit_code);
}

// ── Argument parsing helpers ──────────────────────────────────────────────────

fn first_positional(args: &[String]) -> Option<&str> {
    // Skip any argument that is a flag value (follows a --flag token).
    let mut skip_next = false;
    for a in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a.starts_with("--") {
            // If the flag does not contain '=', the next arg is its value.
            if !a.contains('=') {
                skip_next = true;
            }
            continue;
        }
        // Not a flag and not a flag value → positional argument.
        return Some(a.as_str());
    }
    None
}

fn get_flag_str(args: &[String], flag: &str) -> Option<String> {
    let mut iter = args.iter();
    while let Some(a) = iter.next() {
        if a == flag {
            return iter.next().map(|v| v.clone());
        }
        // Also handle --flag=value
        if let Some(val) = a.strip_prefix(&format!("{flag}=")) {
            return Some(val.to_string());
        }
    }
    None
}

fn get_flag_u64(args: &[String], flag: &str) -> Option<u64> {
    get_flag_str(args, flag).and_then(|s| s.parse().ok())
}

fn get_flag_path(args: &[String], flag: &str) -> Option<PathBuf> {
    get_flag_str(args, flag).map(PathBuf::from)
}
