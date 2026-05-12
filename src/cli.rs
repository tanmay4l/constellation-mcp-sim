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
    /// Check a real executed transaction stream with SIMD-0322 DTAA.
    SerialCheck(SerialCheckArgs),
    /// Sweep quorum and latency parameters.
    Sweep(SweepArgs),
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

    /// Attester threshold required for the whole cycle to be valid.
    #[arg(long, default_value_t = 154)]
    pub block_validity_threshold: u16,

    /// Pshreds required to reconstruct a pslice.
    #[arg(long, default_value_t = 64)]
    pub erasure_threshold: u16,

    /// End of the attestation window in milliseconds.
    #[arg(long, default_value_t = 50)]
    pub attestation_window_ms: u16,

    /// Proposer clock skew in milliseconds.
    #[arg(long, default_value_t = 0)]
    pub clock_skew_ms: i16,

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
    Equivocation,
}

#[derive(Debug, Args, Clone)]
pub struct SerialCheckArgs {
    /// JSON file containing an array of executed transactions.
    #[arg(long)]
    pub input: PathBuf,

    /// Number of standard execution tracks.
    #[arg(long, default_value_t = 4)]
    pub standard_tracks: usize,

    /// Number of vote execution tracks.
    #[arg(long, default_value_t = 1)]
    pub vote_tracks: usize,

    /// Maximum standard-track makespan in compute units.
    #[arg(long, default_value_t = 25_000_000)]
    pub serial_limit: u64,

    /// Write JSON schedule to this path.
    #[arg(long)]
    pub json: Option<PathBuf>,
}

#[derive(Debug, Args, Clone)]
pub struct SweepArgs {
    /// Deterministic RNG seed.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,

    /// Trials per parameter point.
    #[arg(long, default_value_t = 100)]
    pub trials: u32,

    /// Number of concurrent proposers.
    #[arg(long, default_value_t = 16)]
    pub proposers: u16,

    /// Number of active attesters.
    #[arg(long, default_value_t = 256)]
    pub attesters: u16,

    /// Batch compute limit for the merge rule.
    #[arg(long, default_value_t = 1_400_000)]
    pub compute_limit: u64,

    /// Transactions generated per trial.
    #[arg(long, default_value_t = 64)]
    pub transactions: u16,

    /// Quorum values to test.
    #[arg(long, value_delimiter = ',', default_value = "32,64,96,128")]
    pub quorum: Vec<u16>,

    /// Maximum delayed proposer latency values to test.
    #[arg(long, value_delimiter = ',', default_value = "25,40,50,60")]
    pub max_latency_ms: Vec<u16>,

    /// Write JSON report to this path.
    #[arg(long)]
    pub json: Option<PathBuf>,
}
