use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub type ProposerId = u16;
pub type TransactionId = u32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub proposers: u16,
    pub attesters: u16,
    pub block_validity_threshold: u16,
    pub quorum: u16,
    pub erasure_threshold: u16,
    pub attestation_window_ms: u16,
    pub clock_skew_ms: i16,
    pub compute_limit: u64,
    pub transactions: u16,
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.proposers == 0 {
            return Err("proposers must be greater than zero".to_owned());
        }
        if self.attesters == 0 {
            return Err("attesters must be greater than zero".to_owned());
        }
        if self.quorum == 0 || self.quorum > self.attesters {
            return Err("quorum must be in 1..=attesters".to_owned());
        }
        if self.block_validity_threshold == 0 || self.block_validity_threshold > self.attesters {
            return Err("block_validity_threshold must be in 1..=attesters".to_owned());
        }
        if self.erasure_threshold == 0 || self.erasure_threshold > self.attesters {
            return Err("erasure_threshold must be in 1..=attesters".to_owned());
        }
        if self.attestation_window_ms == 0 {
            return Err("attestation_window_ms must be greater than zero".to_owned());
        }
        if self.compute_limit == 0 {
            return Err("compute_limit must be greater than zero".to_owned());
        }
        if self.transactions == 0 {
            return Err("transactions must be greater than zero".to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Transaction {
    pub id: TransactionId,
    pub bid_microlamports_per_cu: u64,
    pub compute_units: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pslice {
    pub proposer: ProposerId,
    pub block_id: u16,
    pub tx_ids: Vec<TransactionId>,
    pub base_arrival_ms: u16,
    pub attester_latencies_ms: Vec<u16>,
    pub clock_skew_ms: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EligibleTx {
    pub tx_id: TransactionId,
    pub bid_microlamports_per_cu: u64,
    pub compute_units: u64,
    pub attestations: u16,
    pub recovered_pshreds: u16,
    pub proposer_count: u16,
    pub proposers: Vec<ProposerId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Batch {
    pub included: Vec<TransactionId>,
    pub carried: Vec<TransactionId>,
    pub used_compute_units: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Violation {
    pub kind: ViolationKind,
    pub tx_id: TransactionId,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ViolationKind {
    EligibleTxExcluded,
    LowerBidIncludedBeforeHigherBid,
    DuplicateExecuted,
    InvalidBlockAttestation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Observation {
    pub attestations: u16,
    pub recovered_pshreds: u16,
}

pub fn observe_pslice(config: &Config, pslice: &Pslice) -> Observation {
    let mut attestations = 0u16;
    let mut recovered_pshreds = 0u16;
    for latency in &pslice.attester_latencies_ms {
        let arrival = i32::from(pslice.base_arrival_ms)
            + i32::from(*latency)
            + i32::from(pslice.clock_skew_ms);
        if arrival >= 0 && arrival < i32::from(config.attestation_window_ms) {
            attestations += 1;
            recovered_pshreds += 1;
        }
    }
    Observation {
        attestations,
        recovered_pshreds,
    }
}

pub fn eligible_transactions(
    config: &Config,
    txs: &[Transaction],
    pslices: &[Pslice],
) -> Vec<EligibleTx> {
    let tx_by_id = txs
        .iter()
        .map(|tx| (tx.id, tx))
        .collect::<BTreeMap<TransactionId, &Transaction>>();
    let mut attestations_by_tx: BTreeMap<TransactionId, u16> = BTreeMap::new();
    let mut recovered_by_tx: BTreeMap<TransactionId, u16> = BTreeMap::new();
    let mut proposers_by_tx: BTreeMap<TransactionId, BTreeSet<ProposerId>> = BTreeMap::new();
    let equivocated = equivocated_proposers(pslices);

    for pslice in pslices {
        if equivocated.contains(&pslice.proposer) {
            continue;
        }
        let observation = observe_pslice(config, pslice);
        if observation.attestations < config.quorum
            || observation.recovered_pshreds < config.erasure_threshold
        {
            continue;
        }
        for tx_id in &pslice.tx_ids {
            let current = attestations_by_tx.entry(*tx_id).or_default();
            *current = (*current).max(observation.attestations);
            let recovered = recovered_by_tx.entry(*tx_id).or_default();
            *recovered = (*recovered).max(observation.recovered_pshreds);
            proposers_by_tx
                .entry(*tx_id)
                .or_default()
                .insert(pslice.proposer);
        }
    }

    let mut eligible = attestations_by_tx
        .into_iter()
        .filter_map(|(tx_id, attestations)| {
            let tx = tx_by_id.get(&tx_id)?;
            let proposer_count = proposers_by_tx
                .get(&tx_id)
                .map_or(0, |proposers| proposers.len() as u16);
            let proposers = proposers_by_tx
                .get(&tx_id)
                .map(|proposers| proposers.iter().copied().collect::<Vec<_>>())
                .unwrap_or_default();
            Some(EligibleTx {
                tx_id,
                bid_microlamports_per_cu: tx.bid_microlamports_per_cu,
                compute_units: tx.compute_units,
                attestations,
                recovered_pshreds: recovered_by_tx.get(&tx_id).copied().unwrap_or_default(),
                proposer_count,
                proposers,
            })
        })
        .collect::<Vec<_>>();

    eligible.sort_by(|left, right| {
        right
            .bid_microlamports_per_cu
            .cmp(&left.bid_microlamports_per_cu)
            .then(left.tx_id.cmp(&right.tx_id))
    });
    eligible
}

pub fn block_is_valid(config: &Config, pslices: &[Pslice]) -> bool {
    let attesters = pslices
        .iter()
        .flat_map(|pslice| observed_attesters(config, pslice))
        .collect::<BTreeSet<_>>();
    attesters.len() as u16 >= config.block_validity_threshold
}

pub fn honest_merge(config: &Config, eligible: &[EligibleTx]) -> Batch {
    let mut included = Vec::new();
    let mut carried = Vec::new();
    let mut used_compute_units = 0u64;
    for tx in eligible {
        let Some(next_compute) = used_compute_units.checked_add(tx.compute_units) else {
            continue;
        };
        if next_compute <= config.compute_limit {
            included.push(tx.tx_id);
            used_compute_units = next_compute;
        } else {
            carried.push(tx.tx_id);
        }
    }
    Batch {
        included,
        carried,
        used_compute_units,
    }
}

pub fn censor_one(eligible: &[EligibleTx], honest: &Batch) -> Batch {
    let Some(target) = honest.included.first() else {
        return honest.clone();
    };
    let included = honest
        .included
        .iter()
        .copied()
        .filter(|tx_id| tx_id != target)
        .collect::<Vec<_>>();
    let used_compute_units = eligible
        .iter()
        .filter(|tx| included.contains(&tx.tx_id))
        .map(|tx| tx.compute_units)
        .sum();
    Batch {
        included,
        carried: honest.carried.clone(),
        used_compute_units,
    }
}

pub fn check_batch(
    config: &Config,
    pslices: &[Pslice],
    eligible: &[EligibleTx],
    batch: &Batch,
) -> Vec<Violation> {
    if !block_is_valid(config, pslices) {
        return vec![Violation {
            kind: ViolationKind::InvalidBlockAttestation,
            tx_id: 0,
            detail: "cycle has too few distinct attesters to be valid".to_owned(),
        }];
    }

    let included = batch.included.iter().copied().collect::<BTreeSet<_>>();
    let honest = honest_merge(config, eligible);
    let honest_included = honest.included.iter().copied().collect::<BTreeSet<_>>();
    let mut violations = Vec::new();

    for tx_id in honest_included.difference(&included) {
        violations.push(Violation {
            kind: ViolationKind::EligibleTxExcluded,
            tx_id: *tx_id,
            detail: "transaction was quorum-backed and fit the honest batch".to_owned(),
        });
    }

    let mut seen = BTreeSet::new();
    for tx_id in &batch.included {
        if !seen.insert(*tx_id) {
            violations.push(Violation {
                kind: ViolationKind::DuplicateExecuted,
                tx_id: *tx_id,
                detail: "duplicate transaction appeared more than once in final batch".to_owned(),
            });
        }
    }

    violations
}

fn observed_attesters(config: &Config, pslice: &Pslice) -> Vec<u16> {
    pslice
        .attester_latencies_ms
        .iter()
        .enumerate()
        .filter_map(|(idx, latency)| {
            let arrival = i32::from(pslice.base_arrival_ms)
                + i32::from(*latency)
                + i32::from(pslice.clock_skew_ms);
            if arrival >= 0 && arrival < i32::from(config.attestation_window_ms) {
                Some(idx as u16)
            } else {
                None
            }
        })
        .collect()
}

fn equivocated_proposers(pslices: &[Pslice]) -> BTreeSet<ProposerId> {
    let mut block_ids_by_proposer: BTreeMap<ProposerId, BTreeSet<u16>> = BTreeMap::new();
    for pslice in pslices {
        block_ids_by_proposer
            .entry(pslice.proposer)
            .or_default()
            .insert(pslice.block_id);
    }
    block_ids_by_proposer
        .into_iter()
        .filter_map(|(proposer, block_ids)| (block_ids.len() > 1).then_some(proposer))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        Batch, Config, Pslice, Transaction, ViolationKind, check_batch, eligible_transactions,
        honest_merge, observe_pslice,
    };

    fn config() -> Config {
        Config {
            proposers: 2,
            attesters: 10,
            block_validity_threshold: 6,
            quorum: 5,
            erasure_threshold: 5,
            attestation_window_ms: 50,
            clock_skew_ms: 0,
            compute_limit: 300,
            transactions: 3,
        }
    }

    #[test]
    fn late_arrival_loses_attestations() {
        let cfg = Config {
            attesters: 3,
            quorum: 2,
            erasure_threshold: 2,
            ..config()
        };
        let pslice = Pslice {
            proposer: 0,
            block_id: 1,
            tx_ids: vec![1],
            base_arrival_ms: 45,
            attester_latencies_ms: vec![0, 4, 6],
            clock_skew_ms: 0,
        };
        let observed = observe_pslice(&cfg, &pslice);
        assert_eq!(observed.attestations, 2);
        assert_eq!(observed.recovered_pshreds, 2);
    }

    #[test]
    fn duplicate_submissions_are_eligible_once() {
        let txs = vec![Transaction {
            id: 1,
            bid_microlamports_per_cu: 10,
            compute_units: 100,
        }];
        let pslices = vec![
            Pslice {
                proposer: 0,
                block_id: 1,
                tx_ids: vec![1],
                base_arrival_ms: 1,
                attester_latencies_ms: vec![0; 10],
                clock_skew_ms: 0,
            },
            Pslice {
                proposer: 1,
                block_id: 1,
                tx_ids: vec![1],
                base_arrival_ms: 1,
                attester_latencies_ms: vec![0; 10],
                clock_skew_ms: 0,
            },
        ];

        let eligible = eligible_transactions(&config(), &txs, &pslices);

        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].proposer_count, 2);
        assert_eq!(eligible[0].proposers, vec![0, 1]);
    }

    #[test]
    fn honest_merge_orders_by_bid_and_compute_limit() {
        let cfg = config();
        let txs = vec![
            Transaction {
                id: 1,
                bid_microlamports_per_cu: 1,
                compute_units: 100,
            },
            Transaction {
                id: 2,
                bid_microlamports_per_cu: 3,
                compute_units: 200,
            },
            Transaction {
                id: 3,
                bid_microlamports_per_cu: 2,
                compute_units: 200,
            },
        ];
        let pslices = vec![Pslice {
            proposer: 0,
            block_id: 1,
            tx_ids: vec![1, 2, 3],
            base_arrival_ms: 1,
            attester_latencies_ms: vec![0; 10],
            clock_skew_ms: 0,
        }];
        let eligible = eligible_transactions(&cfg, &txs, &pslices);
        let batch = honest_merge(&cfg, &eligible);

        assert_eq!(batch.included, vec![2, 1]);
        assert_eq!(batch.carried, vec![3]);
    }

    #[test]
    fn detects_excluded_eligible_transaction() {
        let cfg = config();
        let txs = vec![Transaction {
            id: 1,
            bid_microlamports_per_cu: 10,
            compute_units: 100,
        }];
        let pslices = vec![Pslice {
            proposer: 0,
            block_id: 1,
            tx_ids: vec![1],
            base_arrival_ms: 1,
            attester_latencies_ms: vec![0; 10],
            clock_skew_ms: 0,
        }];
        let eligible = eligible_transactions(&cfg, &txs, &pslices);
        let violations = check_batch(
            &cfg,
            &pslices,
            &eligible,
            &Batch {
                included: Vec::new(),
                carried: Vec::new(),
                used_compute_units: 0,
            },
        );

        assert_eq!(violations[0].kind, ViolationKind::EligibleTxExcluded);
    }

    #[test]
    fn equivocated_proposer_is_dropped() {
        let cfg = config();
        let txs = vec![Transaction {
            id: 1,
            bid_microlamports_per_cu: 10,
            compute_units: 100,
        }];
        let pslices = vec![
            Pslice {
                proposer: 0,
                block_id: 1,
                tx_ids: vec![1],
                base_arrival_ms: 1,
                attester_latencies_ms: vec![0; 10],
                clock_skew_ms: 0,
            },
            Pslice {
                proposer: 0,
                block_id: 2,
                tx_ids: vec![1],
                base_arrival_ms: 1,
                attester_latencies_ms: vec![0; 10],
                clock_skew_ms: 0,
            },
        ];

        assert!(eligible_transactions(&cfg, &txs, &pslices).is_empty());
    }

    #[test]
    fn invalid_block_attestation_is_reported() {
        let cfg = Config {
            block_validity_threshold: 9,
            ..config()
        };
        let txs = vec![Transaction {
            id: 1,
            bid_microlamports_per_cu: 10,
            compute_units: 100,
        }];
        let pslices = vec![Pslice {
            proposer: 0,
            block_id: 1,
            tx_ids: vec![1],
            base_arrival_ms: 1,
            attester_latencies_ms: vec![0, 0, 0, 50, 50, 50, 50, 50, 50, 50],
            clock_skew_ms: 0,
        }];
        let eligible = eligible_transactions(&cfg, &txs, &pslices);
        let violations = check_batch(&cfg, &pslices, &eligible, &honest_merge(&cfg, &eligible));

        assert_eq!(violations[0].kind, ViolationKind::InvalidBlockAttestation);
    }
}
