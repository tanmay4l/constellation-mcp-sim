# constellation-mcp-sim

Executable model for Constellation-style multiple concurrent proposer inclusion rules.

It simulates one 50ms cycle with proposers, attesters, duplicate submissions,
latency, attestation quorum, compute limits, and optional malicious leader
exclusion. The goal is to produce small counterexample traces for protocol
discussion, not to emulate Agave.

```bash
cargo run -- check --scenario leader-censor --trials 1000 --seed 7
cargo run -- check --scenario latency-sweep --json report.json
```

Checks:

- quorum-backed transactions are included when they fit the batch
- leader exclusion is detected when it violates the merge rule
- delayed pshreds lose quorum as attestation windows tighten
- duplicate submissions execute once while counting proposer inclusion work

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```
