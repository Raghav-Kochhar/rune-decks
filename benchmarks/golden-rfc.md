# Golden prompt benchmark

This fixture is the fixed prompt used to compare agent harnesses on Rune Deck. A model receives
`golden-rfc.md` and must produce a 10-slide deck (`deck.json`) with no violations and no rhythm
warnings. Score first-pass success with `deck check --strict --rhythm --json`.

## Prompt

You are writing an architecture RFC deck for engineering leadership. Turn the notes below into
`deck.json` using only typed Rune Deck layouts. Include speaker notes, one data-bound slide with
an assertion, one split slide pairing a Mermaid diagram with code, and an end slide.

### Context

- Proposal: incremental snapshot storage for the build service.
- Today every build re-uploads the full cache; median upload is 41 s.
- Proposal: content-addressed chunks, 1 MiB average, deduplicated across targets.
- Expected impact: 18 s median upload, 64% less storage growth per quarter.
- Risks: chunk metadata index growth and garbage collection cost.
- Rollout: shadow writes for two weeks, then flip by repository allowlist.
- Success metric: p95 upload latency under 20 s with no cache hit-rate regression.
