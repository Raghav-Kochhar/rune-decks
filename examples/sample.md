---
title: Markdown Import Demo
theme: paper
---

# From Markdown to Slides

One typed deck.json from plain notes.

---

## What the compiler maps

- **Bullets**: list items become rows
- **Tables**: GFM tables become data cells
- **Code**: fenced blocks keep their language
- **Mermaid**: flowcharts become diagrams

<!-- notes: Emphasize that every mapped element is a typed layout, not a screenshot. -->

---

## Throughput by quant

| Quant | VRAM | Speed |
| :--- | ---: | ---: |
| Q4_K_M | 4.1 GB | 84 tok/s |
| Q6_K | 5.4 GB | 71 tok/s |

---

## A small function

```rust filename=render.rs
fn render(line: &str) -> Pixels {
    vector_shape(line)
}
```

---

## Scaled dot-product attention

```math
\text{Attention}(Q,K,V) = \text{softmax}(\frac{QK^T}{\sqrt{d_k}})V
```

---

## Request flow

```mermaid
flowchart LR
  C[Client] --> R(Router)
  R -->|batch| W[Worker]
  W -.-> KV[(KV cache)]
```

---

## From the field

> The best slide is the one an agent can verify.
> — Rune Deck, Design principle
