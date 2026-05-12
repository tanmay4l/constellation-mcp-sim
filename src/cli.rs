use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = env!("CARGO_PKG_NAME"), about = env!("CARGO_PKG_DESCRIPTION"))]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check Constellation-style inclusion properties.
    Check(CheckArgs),
}

#[derive(Debug, Args, Clone)]
pub struct CheckArgs {
    /// Scenario to execute.
    #[arg(long, value_enum, default_value_t = Scenario::Baseline)]
    pub scenario: Scenario,

    /// Deterministic RNG seed.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,

    /// Number of randomized trials.
    #[arg(long, default_value_t = 100)]
    pub trials: u32,

    /// Number of concurrent proposers.
    #[arg(long, default_value_t = 16)]
    pub proposers: u16,

    /// Number of active attesters.
    #[arg(long, default_value_t = 256)]
    pub attesters: u16,

    /// Attestations required for a pslice to be eligible.
    #[arg(long, default_value_t = 64)]
    pub quorum: u16,

    /// Batch compute limit for the merge rule.
    #[arg(long, default_value_t = 1_400_000)]
    pub compute_limit: u64,

    /// Transactions generated per trial.
    #[arg(long, default_value_t = 64)]
    pub transactions: u16,

    /// Write JSON report to this path.
    #[arg(long)]
    pub json: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum Scenario {
    Baseline,
    LeaderCensor,
    LatencySweep,
    DuplicateSubmissions,
}
