use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{
    cli::{CheckArgs, Scenario, SweepArgs},
    model::{
        Batch, Config, Pslice, Transaction, censor_one, check_batch, eligible_transactions,
        honest_merge,
    },
    report::{
        ScenarioReport, SweepPoint, SweepReport, Trace, TraceTx, TrialSummary, scenario_name,
    },
};

pub fn run(args: &CheckArgs) -> Result<ScenarioReport, String> {
    let config = Config {
        proposers: args.proposers,
        attesters: args.attesters,
        quorum: args.quorum,
        block_validity_threshold: args.block_validity_threshold,
        erasure_threshold: args.erasure_threshold,
        attestation_window_ms: args.attestation_window_ms,
        clock_skew_ms: args.clock_skew_ms,
        compute_limit: args.compute_limit,
        transactions: args.transactions,
    };
    run_scenario(config, args.scenario, args.seed, args.trials, None)
}

fn run_scenario(
    config: Config,
    scenario: Scenario,
    seed: u64,
    trials: u32,
    max_latency_ms: Option<u16>,
) -> Result<ScenarioReport, String> {
    config.validate()?;
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut summaries = Vec::with_capacity(trials as usize);
    let mut total_violations = 0u32;
    let mut trials_with_violations = 0u32;
    let mut total_eligible_transactions = 0usize;
    let mut total_included_transactions = 0usize;
    let mut first_trace = None;

    for trial in 0..trials {
        let state = generate_trial(&config, scenario, trial, max_latency_ms, &mut rng);
        let eligible = eligible_transactions(&config, &state.transactions, &state.pslices);
        let honest = honest_merge(&config, &eligible);
        let batch = match scenario {
            Scenario::LeaderCensor => censor_one(&eligible, &honest),
            _ => honest,
        };
        let violations = check_batch(&config, &state.pslices, &eligible, &batch);

        if !violations.is_empty() {
            trials_with_violations += 1;
            if first_trace.is_none() {
                first_trace = Some(Trace {
                    trial,
                    detail: violations[0].detail.clone(),
                    tx_ids: violations.iter().map(|violation| violation.tx_id).collect(),
                    eligible_transactions: eligible
                        .iter()
                        .take(16)
                        .map(|tx| TraceTx {
                            tx_id: tx.tx_id,
                            bid_microlamports_per_cu: tx.bid_microlamports_per_cu,
                            compute_units: tx.compute_units,
                            attestations: tx.attestations,
                            recovered_pshreds: tx.recovered_pshreds,
                            proposers: tx.proposers.clone(),
                        })
                        .collect(),
                });
            }
        }
        total_violations += violations.len() as u32;
        total_eligible_transactions += eligible.len();
        total_included_transactions += batch.included.len();
        summaries.push(TrialSummary {
            trial,
            eligible_transactions: eligible.len(),
            included_transactions: batch.included.len(),
            violations: violations.len(),
        });
    }

    Ok(ScenarioReport {
        scenario: scenario_name(scenario).to_owned(),
        seed,
        config,
        trials,
        average_eligible_transactions: average(total_eligible_transactions, trials),
        average_included_transactions: average(total_included_transactions, trials),
        trials_with_violations,
        total_violations,
        summaries,
        first_trace,
    })
}

pub fn sweep(args: &SweepArgs) -> Result<SweepReport, String> {
    let mut points = Vec::new();
    for quorum in &args.quorum {
        for max_latency_ms in &args.max_latency_ms {
            let config = Config {
                proposers: args.proposers,
                attesters: args.attesters,
                block_validity_threshold: (u32::from(args.attesters) * 3 / 5) as u16,
                quorum: *quorum,
                erasure_threshold: *quorum,
                attestation_window_ms: 50,
                clock_skew_ms: 0,
                compute_limit: args.compute_limit,
                transactions: args.transactions,
            };
            let report = run_scenario(
                config,
                Scenario::LatencySweep,
                args.seed + u64::from(*quorum) + u64::from(*max_latency_ms),
                args.trials,
                Some(*max_latency_ms),
            )?;
            points.push(SweepPoint {
                quorum: *quorum,
                max_latency_ms: *max_latency_ms,
                average_eligible_transactions: report.average_eligible_transactions,
                average_included_transactions: report.average_included_transactions,
                trials_with_violations: report.trials_with_violations,
            });
        }
    }
    Ok(SweepReport {
        seed: args.seed,
        trials_per_point: args.trials,
        points,
    })
}

fn average(total: usize, count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        total as f64 / f64::from(count)
    }
}

struct TrialState {
    transactions: Vec<Transaction>,
    pslices: Vec<Pslice>,
}

fn generate_trial(
    config: &Config,
    scenario: Scenario,
    trial: u32,
    max_latency_ms: Option<u16>,
    rng: &mut ChaCha8Rng,
) -> TrialState {
    let transactions = (0..config.transactions)
        .map(|idx| Transaction {
            id: trial * u32::from(config.transactions) + u32::from(idx),
            bid_microlamports_per_cu: rng.random_range(1..=10_000),
            compute_units: rng.random_range(20_000..=220_000),
        })
        .collect::<Vec<_>>();

    let mut pslices = (0..config.proposers)
        .map(|proposer| Pslice {
            proposer,
            block_id: block_id_for(scenario, proposer),
            tx_ids: Vec::new(),
            base_arrival_ms: arrival_for(scenario, proposer, max_latency_ms, rng),
            attester_latencies_ms: attester_latencies(
                config,
                scenario,
                proposer,
                max_latency_ms,
                rng,
            ),
            clock_skew_ms: config.clock_skew_ms,
        })
        .collect::<Vec<_>>();

    for tx in &transactions {
        let submission_count = match scenario {
            Scenario::DuplicateSubmissions => rng.random_range(2..=4).min(config.proposers),
            _ => 1,
        };
        for _ in 0..submission_count {
            let proposer = rng.random_range(0..config.proposers) as usize;
            pslices[proposer].tx_ids.push(tx.id);
        }
    }

    if scenario == Scenario::Equivocation
        && let Some(original) = pslices.iter().find(|pslice| pslice.proposer == 0).cloned()
    {
        let mut equivocation = original;
        equivocation.block_id = 2;
        pslices.push(equivocation);
    }

    TrialState {
        transactions,
        pslices,
    }
}

fn block_id_for(_scenario: Scenario, _proposer: u16) -> u16 {
    1
}

fn arrival_for(
    scenario: Scenario,
    proposer: u16,
    max_latency_ms: Option<u16>,
    rng: &mut ChaCha8Rng,
) -> u16 {
    match scenario {
        Scenario::LatencySweep if proposer.is_multiple_of(4) => {
            rng.random_range(20..=max_latency_ms.unwrap_or(60))
        }
        Scenario::LatencySweep => rng.random_range(0..=25),
        _ => rng.random_range(0..=20),
    }
}

fn attester_latencies(
    config: &Config,
    scenario: Scenario,
    proposer: u16,
    max_latency_ms: Option<u16>,
    rng: &mut ChaCha8Rng,
) -> Vec<u16> {
    let max = match scenario {
        Scenario::LatencySweep if proposer.is_multiple_of(4) => max_latency_ms.unwrap_or(30),
        Scenario::LatencySweep => 8,
        _ => 4,
    };
    (0..config.attesters)
        .map(|_| rng.random_range(0..=max))
        .collect()
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Batch>();
}
