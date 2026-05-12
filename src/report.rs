use serde::{Deserialize, Serialize};

use crate::{cli::Scenario, model::Config};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrialSummary {
    pub trial: u32,
    pub eligible_transactions: usize,
    pub included_transactions: usize,
    pub violations: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScenarioReport {
    pub scenario: String,
    pub seed: u64,
    pub config: Config,
    pub trials: u32,
    pub average_eligible_transactions: f64,
    pub average_included_transactions: f64,
    pub trials_with_violations: u32,
    pub total_violations: u32,
    pub summaries: Vec<TrialSummary>,
    pub first_trace: Option<Trace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trace {
    pub trial: u32,
    pub detail: String,
    pub tx_ids: Vec<u32>,
    pub eligible_transactions: Vec<TraceTx>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TraceTx {
    pub tx_id: u32,
    pub bid_microlamports_per_cu: u64,
    pub compute_units: u64,
    pub attestations: u16,
    pub recovered_pshreds: u16,
    pub proposers: Vec<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SweepReport {
    pub seed: u64,
    pub trials_per_point: u32,
    pub points: Vec<SweepPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SweepPoint {
    pub quorum: u16,
    pub max_latency_ms: u16,
    pub average_eligible_transactions: f64,
    pub average_included_transactions: f64,
    pub trials_with_violations: u32,
}

impl ScenarioReport {
    pub fn status_line(&self) -> String {
        format!(
            "{}: {}/{} trials violated, {} total violations, avg eligible {:.2}, avg included {:.2}",
            self.scenario,
            self.trials_with_violations,
            self.trials,
            self.total_violations,
            self.average_eligible_transactions,
            self.average_included_transactions
        )
    }
}

pub fn scenario_name(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Baseline => "baseline",
        Scenario::LeaderCensor => "leader-censor",
        Scenario::LatencySweep => "latency-sweep",
        Scenario::DuplicateSubmissions => "duplicate-submissions",
        Scenario::Equivocation => "equivocation",
    }
}
