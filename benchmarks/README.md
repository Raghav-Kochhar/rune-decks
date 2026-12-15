# Agent benchmark

`golden-rfc.md` and `golden-metrics.csv` are the shared inputs for a first-pass deck generation
test. Give a model only the prompt in `golden-rfc.md` plus the Rune Deck `SKILL.md`, then score its
`deck.json` with:

```sh
deck check deck.json --strict --rhythm --json
```

Track: first-pass clean rate (target >= 90%), number of repair turns, and wall-clock time.
`golden-deck.json` is the reference output checked by `tests/features.rs`; it is not shown to the
model under test.

`agent-smoke-deck.json` is the six-slide deck produced by a fresh agent given only `SKILL.md`,
the release binaries (`deck`, `rune-deck`, `deck-check`) and an empty sandbox; it is verified by
`scripts/agent-smoke.sh` against a checksum-installed release archive with
`deck check --strict --rhythm --json` and a vector PDF build.
