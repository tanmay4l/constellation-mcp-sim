use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type AccountId = u64;
pub type TxId = u64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SerialConfig {
    pub standard_tracks: usize,
    pub vote_tracks: usize,
    pub serial_limit: u64,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            standard_tracks: 4,
            vote_tracks: 1,
            serial_limit: 25_000_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutedTx {
    pub id: TxId,
    pub compute_units: u64,
    #[serde(default)]
    pub writable_accounts: Vec<AccountId>,
    #[serde(default)]
    pub readonly_accounts: Vec<AccountId>,
    #[serde(default)]
    pub simple_vote: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Assignment {
    pub tx_id: TxId,
    pub track: usize,
    pub vote_track: bool,
    pub dependency_cus: u64,
    pub start_cus: u64,
    pub end_cus: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SerialSchedule {
    pub config: SerialConfig,
    pub standard_track_cus: Vec<u64>,
    pub vote_track_cus: Vec<u64>,
    pub makespan: u64,
    pub serial_limit_exceeded_at: Option<TxId>,
    pub assignments: Vec<Assignment>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DtaaError {
    #[error("standard_tracks must be greater than zero")]
    EmptyStandardTracks,
    #[error("vote_tracks must be greater than zero")]
    EmptyVoteTracks,
    #[error("serial_limit must be greater than zero")]
    EmptySerialLimit,
    #[error("duplicate transaction id {0}")]
    DuplicateTransactionId(TxId),
    #[error("transaction {0} compute_units overflowed")]
    ComputeOverflow(TxId),
}

pub fn assign_transactions(
    config: SerialConfig,
    transactions: &[ExecutedTx],
) -> Result<SerialSchedule, DtaaError> {
    validate_config(&config)?;

    let mut standard_track_cus = vec![0; config.standard_tracks];
    let mut vote_track_cus = vec![0; config.vote_tracks];
    let mut assignments = Vec::with_capacity(transactions.len());
    let mut seen_tx_ids = BTreeSet::new();
    let mut account_writes: BTreeMap<AccountId, u64> = BTreeMap::new();
    let mut account_reads: BTreeMap<AccountId, u64> = BTreeMap::new();
    let mut serial_limit_exceeded_at = None;

    for tx in transactions {
        if !seen_tx_ids.insert(tx.id) {
            return Err(DtaaError::DuplicateTransactionId(tx.id));
        }

        let dependency_cus = dependency_cus(tx, &account_writes, &account_reads);
        let tracks = if tx.simple_vote {
            &mut vote_track_cus
        } else {
            &mut standard_track_cus
        };
        let track = choose_track(tracks, dependency_cus);
        let start_cus = tracks[track].max(dependency_cus);
        let end_cus = start_cus
            .checked_add(tx.compute_units)
            .ok_or(DtaaError::ComputeOverflow(tx.id))?;

        tracks[track] = end_cus;
        update_account_dependencies(tx, end_cus, &mut account_writes, &mut account_reads);

        if !tx.simple_vote && end_cus > config.serial_limit && serial_limit_exceeded_at.is_none() {
            serial_limit_exceeded_at = Some(tx.id);
        }

        assignments.push(Assignment {
            tx_id: tx.id,
            track,
            vote_track: tx.simple_vote,
            dependency_cus,
            start_cus,
            end_cus,
        });
    }

    let makespan = standard_track_cus.iter().copied().max().unwrap_or_default();
    Ok(SerialSchedule {
        config,
        standard_track_cus,
        vote_track_cus,
        makespan,
        serial_limit_exceeded_at,
        assignments,
    })
}

fn validate_config(config: &SerialConfig) -> Result<(), DtaaError> {
    if config.standard_tracks == 0 {
        return Err(DtaaError::EmptyStandardTracks);
    }
    if config.vote_tracks == 0 {
        return Err(DtaaError::EmptyVoteTracks);
    }
    if config.serial_limit == 0 {
        return Err(DtaaError::EmptySerialLimit);
    }
    Ok(())
}

fn dependency_cus(
    tx: &ExecutedTx,
    account_writes: &BTreeMap<AccountId, u64>,
    account_reads: &BTreeMap<AccountId, u64>,
) -> u64 {
    let readonly_deps = tx
        .readonly_accounts
        .iter()
        .filter_map(|account| account_writes.get(account));
    let writable_deps = tx.writable_accounts.iter().flat_map(|account| {
        [account_writes.get(account), account_reads.get(account)]
            .into_iter()
            .flatten()
    });
    readonly_deps
        .chain(writable_deps)
        .copied()
        .max()
        .unwrap_or(0)
}

fn update_account_dependencies(
    tx: &ExecutedTx,
    end_cus: u64,
    account_writes: &mut BTreeMap<AccountId, u64>,
    account_reads: &mut BTreeMap<AccountId, u64>,
) {
    for account in &tx.readonly_accounts {
        let read_end = account_reads.entry(*account).or_default();
        *read_end = (*read_end).max(end_cus);
    }
    for account in &tx.writable_accounts {
        account_writes.insert(*account, end_cus);
        account_reads.remove(account);
    }
}

fn choose_track(track_cus: &[u64], dependency_cus: u64) -> usize {
    let mut best_under_or_equal = None;
    for (idx, cus) in track_cus.iter().copied().enumerate() {
        if cus <= dependency_cus && best_under_or_equal.is_none_or(|(_, best_cus)| cus > best_cus) {
            best_under_or_equal = Some((idx, cus));
        }
    }
    if let Some((idx, _)) = best_under_or_equal {
        return idx;
    }

    track_cus
        .iter()
        .copied()
        .enumerate()
        .min_by_key(|(_, cus)| *cus)
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{DtaaError, ExecutedTx, SerialConfig, assign_transactions};

    fn tx(id: u64, compute_units: u64, writable: &[u64], readonly: &[u64]) -> ExecutedTx {
        ExecutedTx {
            id,
            compute_units,
            writable_accounts: writable.to_vec(),
            readonly_accounts: readonly.to_vec(),
            simple_vote: false,
        }
    }

    #[test]
    fn independent_transactions_use_parallel_tracks() {
        let schedule = assign_transactions(
            SerialConfig {
                serial_limit: 1_000,
                ..SerialConfig::default()
            },
            &[tx(1, 100, &[1], &[]), tx(2, 100, &[2], &[])],
        )
        .unwrap();

        assert_eq!(schedule.standard_track_cus, vec![100, 100, 0, 0]);
        assert_eq!(schedule.makespan, 100);
        assert_eq!(schedule.assignments[0].track, 0);
        assert_eq!(schedule.assignments[1].track, 1);
    }

    #[test]
    fn writable_account_contention_creates_dependency_path() {
        let schedule = assign_transactions(
            SerialConfig::default(),
            &[tx(1, 100, &[1], &[]), tx(2, 50, &[1], &[])],
        )
        .unwrap();

        assert_eq!(schedule.assignments[1].dependency_cus, 100);
        assert_eq!(schedule.assignments[1].start_cus, 100);
        assert_eq!(schedule.assignments[1].end_cus, 150);
        assert_eq!(schedule.makespan, 150);
    }

    #[test]
    fn readonly_transactions_can_run_together_after_prior_write() {
        let schedule = assign_transactions(
            SerialConfig::default(),
            &[
                tx(1, 100, &[1], &[]),
                tx(2, 20, &[], &[1]),
                tx(3, 30, &[], &[1]),
            ],
        )
        .unwrap();

        assert_eq!(schedule.assignments[1].start_cus, 100);
        assert_eq!(schedule.assignments[2].start_cus, 100);
        assert_eq!(schedule.makespan, 130);
    }

    #[test]
    fn vote_tracks_are_tracked_but_ignored_for_makespan_limit() {
        let mut vote = tx(1, 10_000, &[1], &[]);
        vote.simple_vote = true;
        let schedule = assign_transactions(
            SerialConfig {
                serial_limit: 100,
                ..SerialConfig::default()
            },
            &[vote],
        )
        .unwrap();

        assert_eq!(schedule.vote_track_cus, vec![10_000]);
        assert_eq!(schedule.makespan, 0);
        assert_eq!(schedule.serial_limit_exceeded_at, None);
    }

    #[test]
    fn vote_transaction_can_be_parent_of_standard_transaction() {
        let mut vote = tx(1, 100, &[1], &[]);
        vote.simple_vote = true;
        let schedule =
            assign_transactions(SerialConfig::default(), &[vote, tx(2, 50, &[1], &[])]).unwrap();

        assert_eq!(schedule.assignments[1].dependency_cus, 100);
        assert_eq!(schedule.assignments[1].start_cus, 100);
        assert_eq!(schedule.makespan, 150);
    }

    #[test]
    fn reports_first_serial_limit_failure() {
        let schedule = assign_transactions(
            SerialConfig {
                standard_tracks: 1,
                serial_limit: 120,
                ..SerialConfig::default()
            },
            &[tx(1, 100, &[1], &[]), tx(2, 50, &[1], &[])],
        )
        .unwrap();

        assert_eq!(schedule.serial_limit_exceeded_at, Some(2));
    }

    #[test]
    fn rejects_duplicate_transaction_ids() {
        let err = assign_transactions(
            SerialConfig::default(),
            &[tx(1, 100, &[], &[]), tx(1, 50, &[], &[])],
        )
        .unwrap_err();

        assert_eq!(err, DtaaError::DuplicateTransactionId(1));
    }
}
