# Evaluation and Reproducibility

Mido evaluation is implemented in the Rust `mido-evaluator` crate and consumes
the protocol event stream produced by `mido-server`.

## Rust evaluator

`mido-evaluator` provides:

- Run efficiency, cost, robustness, and safety metrics.
- Deterministic expectation grading.
- Stable hashes for protocol values.
- Protocol trace summaries shared with the server runtime.

Run the Rust evaluator tests with:

```bash
cargo test -p mido-evaluator
```

The checked-in fixture cases live under `docs/evals/`. Applications can call the
crate APIs from their own Rust harness and persist reports alongside their run
event store.

Request payloads and tool handlers should remain outside artifact hashes unless
an evaluation explicitly opts into including them.
