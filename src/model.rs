use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub type ProposerId = u16;
pub type TransactionId = u32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub proposers: u16,
    pub attesters: u16,
    pub quorum: u16,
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
    pub tx_ids: Vec<TransactionId>,
    pub arrival_ms: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EligibleTx {
    pub tx_id: TransactionId,
    pub bid_microlamports_per_cu: u64,
    pub compute_units: u64,
    pub attestations: u16,
    pub proposer_count: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Batch {
    pub included: Vec<TransactionId>,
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
}

pub fn attestations(attesters: u16, arrival_ms: u16, attestation_window_ms: u16) -> u16 {
    if arrival_ms >= attestation_window_ms {
        return 0;
    }
    let remaining = u32::from(attestation_window_ms - arrival_ms);
    let window = u32::from(attestation_window_ms);
    let observed = (u32::from(attesters) * remaining) / window;
    observed.min(u32::from(attesters)) as u16
}

pub fn eligible_transactions(
    config: &Config,
    txs: &[Transaction],
    pslices: &[Pslice],
    attestation_window_ms: u16,
) -> Vec<EligibleTx> {
    let tx_by_id = txs
        .iter()
        .map(|tx| (tx.id, tx))
        .collect::<BTreeMap<TransactionId, &Transaction>>();
    let mut attestations_by_tx: BTreeMap<TransactionId, u16> = BTreeMap::new();
    let mut proposers_by_tx: BTreeMap<TransactionId, BTreeSet<ProposerId>> = BTreeMap::new();

    for pslice in pslices {
        let count = attestations(config.attesters, pslice.arrival_ms, attestation_window_ms);
        if count < config.quorum {
            continue;
        }
        for tx_id in &pslice.tx_ids {
            let current = attestations_by_tx.entry(*tx_id).or_default();
            *current = (*current).max(count);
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
            Some(EligibleTx {
                tx_id,
                bid_microlamports_per_cu: tx.bid_microlamports_per_cu,
                compute_units: tx.compute_units,
                attestations,
                proposer_count,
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

pub fn honest_merge(config: &Config, eligible: &[EligibleTx]) -> Batch {
    let mut included = Vec::new();
    let mut used_compute_units = 0u64;
    for tx in eligible {
        let Some(next_compute) = used_compute_units.checked_add(tx.compute_units) else {
            continue;
        };
        if next_compute <= config.compute_limit {
            included.push(tx.tx_id);
            used_compute_units = next_compute;
        }
    }
    Batch {
        included,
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
        used_compute_units,
    }
}

pub fn check_batch(config: &Config, eligible: &[EligibleTx], batch: &Batch) -> Vec<Violation> {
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

#[cfg(test)]
mod tests {
    use super::{
        Batch, Config, Pslice, Transaction, ViolationKind, attestations, check_batch,
        eligible_transactions, honest_merge,
    };

    fn config() -> Config {
        Config {
            proposers: 2,
            attesters: 10,
            quorum: 5,
            compute_limit: 300,
            transactions: 3,
        }
    }

    #[test]
    fn late_arrival_loses_attestations() {
        assert_eq!(attestations(100, 0, 50), 100);
        assert_eq!(attestations(100, 25, 50), 50);
        assert_eq!(attestations(100, 50, 50), 0);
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
                tx_ids: vec![1],
                arrival_ms: 1,
            },
            Pslice {
                proposer: 1,
                tx_ids: vec![1],
                arrival_ms: 1,
            },
        ];

        let eligible = eligible_transactions(&config(), &txs, &pslices, 50);

        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].proposer_count, 2);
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
            tx_ids: vec![1, 2, 3],
            arrival_ms: 1,
        }];
        let eligible = eligible_transactions(&cfg, &txs, &pslices, 50);
        let batch = honest_merge(&cfg, &eligible);

        assert_eq!(batch.included, vec![2, 1]);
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
            tx_ids: vec![1],
            arrival_ms: 1,
        }];
        let eligible = eligible_transactions(&cfg, &txs, &pslices, 50);
        let violations = check_batch(
            &cfg,
            &eligible,
            &Batch {
                included: Vec::new(),
                used_compute_units: 0,
            },
        );

        assert_eq!(violations[0].kind, ViolationKind::EligibleTxExcluded);
    }
}
