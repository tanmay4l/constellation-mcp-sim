use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{
    cli::{CheckArgs, Scenario},
    model::{
        Batch, Config, Pslice, Transaction, censor_one, check_batch, eligible_transactions,
        honest_merge,
    },
    report::{ScenarioReport, Trace, TrialSummary, scenario_name},
};

const ATTESTATION_WINDOW_MS: u16 = 50;

pub fn run(args: &CheckArgs) -> Result<ScenarioReport, String> {
    let config = Config {
        proposers: args.proposers,
        attesters: args.attesters,
        quorum: args.quorum,
        compute_limit: args.compute_limit,
        transactions: args.transactions,
    };
    config.validate()?;

    let mut rng = ChaCha8Rng::seed_from_u64(args.seed);
    let mut summaries = Vec::with_capacity(args.trials as usize);
    let mut total_violations = 0u32;
    let mut trials_with_violations = 0u32;
    let mut total_eligible_transactions = 0usize;
    let mut total_included_transactions = 0usize;
    let mut first_trace = None;

    for trial in 0..args.trials {
        let state = generate_trial(&config, args.scenario, trial, &mut rng);
        let eligible = eligible_transactions(
            &config,
            &state.transactions,
            &state.pslices,
            ATTESTATION_WINDOW_MS,
        );
        let honest = honest_merge(&config, &eligible);
        let batch = match args.scenario {
            Scenario::LeaderCensor => censor_one(&eligible, &honest),
            _ => honest,
        };
        let violations = check_batch(&config, &eligible, &batch);

        if !violations.is_empty() {
            trials_with_violations += 1;
            if first_trace.is_none() {
                first_trace = Some(Trace {
                    trial,
                    detail: violations[0].detail.clone(),
                    tx_ids: violations.iter().map(|violation| violation.tx_id).collect(),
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
        scenario: scenario_name(args.scenario).to_owned(),
        seed: args.seed,
        config,
        trials: args.trials,
        average_eligible_transactions: average(total_eligible_transactions, args.trials),
        average_included_transactions: average(total_included_transactions, args.trials),
        trials_with_violations,
        total_violations,
        summaries,
        first_trace,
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
            tx_ids: Vec::new(),
            arrival_ms: arrival_for(scenario, proposer, rng),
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

    TrialState {
        transactions,
        pslices,
    }
}

fn arrival_for(scenario: Scenario, proposer: u16, rng: &mut ChaCha8Rng) -> u16 {
    match scenario {
        Scenario::LatencySweep if proposer.is_multiple_of(4) => rng.random_range(35..=60),
        Scenario::LatencySweep => rng.random_range(0..=25),
        _ => rng.random_range(0..=20),
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Batch>();
}
