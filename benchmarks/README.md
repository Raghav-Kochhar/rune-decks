# Agent Benchmarks

This folder holds two repeatable benchmarks for measuring how reliably an AI agent can author valid Rune Deck presentations without human intervention.

## 1. First-Pass RFC Benchmark

Test how cleanly a model converts an engineering RFC and benchmark data into a finished deck on the first try:

- **Inputs given to the model:** `golden-rfc.md`, `golden-metrics.csv`, and the repo's [SKILL.md](../SKILL.md).
- **Reference output (withheld from the model):** `golden-deck.json`, validated by `tests/features.rs`.
- **Scoring command:**

```sh
deck check deck.json --strict --rhythm --json
```

**Metrics to track:** first-pass clean rate (target `>= 90%`), repair turns needed to reach exit `0`, and wall-clock time.

## 2. Fresh-Agent Smoke Test

`agent-smoke-deck.json` is a six-slide deck authored from scratch by a fresh agent given only [SKILL.md](../SKILL.md), the single release binary (`deck`), and an empty sandbox.

With a release archive available (in `dist/release`, or via `AGENT_SMOKE_ARCHIVE`/`AGENT_SMOKE_SUMS`), run `sh scripts/agent-smoke.sh` to install a checksum-verified release archive into a clean directory and confirm `agent-smoke-deck.json` passes `deck check --strict --rhythm --json` and produces a vector PDF recorded in `BLAKE3SUMS`.
