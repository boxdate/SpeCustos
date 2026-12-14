use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// SpeCustos (`custos`) — Deterministic static specification verifier powered by Z3.
#[derive(Debug, Parser)]
#[command(name = "custos", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Verify a Verification IR JSON specification across all 4 Lv1 checks.
    Verify {
        /// Path to the Verification IR JSON file (use '-' to read from stdin).
        #[arg(long)]
        ir: PathBuf,

        /// Output format for the verification report.
        #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
        format: OutputFormat,

        /// Z3 solver timeout per query in milliseconds.
        #[arg(long, default_value_t = 5000)]
        timeout_ms: u64,

        /// Maximum number of distinct conditional conflicts to enumerate.
        #[arg(long, default_value_t = 5)]
        max_conflicts: usize,
    },

    /// Output the JSON Schema for Verification IR v0.1.0 to stdout.
    Schema,

    /// Generate a minimal valid Verification IR template.
    Init {
        /// Optional output file path (writes to stdout when omitted).
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Human,
    Json,
}
