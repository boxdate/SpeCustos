mod cli;
mod error;
mod format;
mod init_template;

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use custos_ir::VerificationIr;
use custos_verify::{VerifyOptions, verify};

use crate::cli::{Cli, Commands, OutputFormat};
use crate::error::CliError;

const EXIT_OK: u8 = 0;
const EXIT_VIOLATION: u8 = 1;
const EXIT_ERROR: u8 = 10;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            let report = miette::Report::new(err);
            eprintln!("{report:?}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn run(cli: Cli) -> Result<u8, CliError> {
    match cli.command {
        Commands::Verify {
            ir: path,
            format,
            timeout_ms,
            max_conflicts,
        } => {
            let content = read_ir_source(&path)?;
            let ir: VerificationIr = serde_json::from_str(&content)?;
            ir.validate()?;

            let options = VerifyOptions {
                timeout_ms,
                max_conflicts,
            };
            let report = verify(&ir, &options)?;

            let rendered = match format {
                OutputFormat::Human => format::format_human(&report),
                OutputFormat::Json => format::format_json(&report)?,
            };
            println!("{rendered}");

            Ok(if report.passed {
                EXIT_OK
            } else {
                EXIT_VIOLATION
            })
        }
        Commands::Schema => {
            let schema = VerificationIr::json_schema();
            let json = serde_json::to_string_pretty(&schema)?;
            println!("{json}");
            Ok(EXIT_OK)
        }
        Commands::Init { out } => {
            if let Some(path) = out {
                fs::write(&path, init_template::INIT_TEMPLATE).map_err(|source| CliError::Io {
                    path: path.display().to_string(),
                    source,
                })?;
            } else {
                print!("{}", init_template::INIT_TEMPLATE);
            }
            Ok(EXIT_OK)
        }
    }
}

fn read_ir_source(path: &Path) -> Result<String, CliError> {
    if path.as_os_str() == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|source| CliError::Io {
                path: "<stdin>".to_string(),
                source,
            })?;
        return Ok(buf);
    }

    fs::read_to_string(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })
}
