# Assumptions

This is an executable model for discussion, not an Agave implementation.

Modeled:

- 50ms Constellation-style cycles.
- Multiple concurrent proposers.
- Per-attester pshred observations.
- Proposer inclusion threshold and block attestation threshold.
- Erasure threshold for reconstructing a proposer pslice.
- Equivocation: one proposer signing conflicting block IDs is dropped.
- Merge rule that orders eligible transactions by bid per CU.
- Carry-over when an eligible transaction does not fit the current compute budget.

Simplified:

- Stake is treated as equal per attester.
- Pshreds are modeled as observed/not observed, not as real erasure-coded data.
- Account locking and virtual parallel execution are represented only by a scalar compute budget.
- Network latency is synthetic and deterministic by seed.
- Fees are represented by bid per CU only.

Properties checked:

- A quorum-backed transaction that fits the honest batch must not be excluded.
- Duplicate submissions execute at most once.
- Equivocating proposers do not make transactions eligible.
- Cycles with insufficient distinct attesters are invalid.
- Sweep output shows how quorum and latency change eligibility.
