# constellation-mcp-sim

Executable model for Constellation-style multiple concurrent proposer inclusion rules.

It simulates one 50ms cycle with proposers, per-attester pshred observations,
erasure threshold, duplicate submissions, latency, clock skew, attestation
quorum, compute limits, and optional malicious leader exclusion. The goal is to
produce small counterexample traces for protocol discussion, not to emulate
Agave.

It also includes a SIMD-0322-style deterministic transaction assignment
algorithm for checking serial execution makespan from an executed transaction
stream.

```bash
cargo run -- check --scenario leader-censor --trials 1000 --seed 7
cargo run -- serial-check --input executed-txs.json --json schedule.json
cargo run -- check --scenario latency-sweep --json report.json
cargo run -- sweep --trials 100 --quorum 32,64,96 --max-latency-ms 25,40,60
```

Checks:

- quorum-backed transactions are included when they fit the batch
- leader exclusion is detected when it violates the merge rule
- delayed pshreds lose quorum as attestation windows tighten
- duplicate submissions execute once while counting proposer inclusion work
- parameter sweeps show how quorum and latency affect eligibility
- serial execution replay constraints use account-lock dependencies and vote tracks

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```
