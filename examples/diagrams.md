---
title: Expanded Diagrams
theme: paper
---

# Diagram types, one fence

Every Mermaid block renders through rune-mermaid, with no web view.

---

## Request lifecycle

```mermaid
sequenceDiagram
  autonumber
  participant U as User
  participant A as API
  participant Q as Queue
  U->>A: POST /decks
  A->>Q: enqueue build
  Note over A,Q: jobs run off the request
  Q-->>A: build done
  A-->>U: 201 Created
```

---

## Build states

```mermaid
stateDiagram-v2
  [*] --> Queued
  Queued --> Running : start
  Running --> Shipped : pass
  Running --> Failed : fail
  Shipped --> [*]
  Failed --> [*]
```

---

## One renderer

Every diagram type shares one native renderer and one theme.

---

## Domain model

```mermaid
classDiagram
  class Order {
    +id: UUID
    +total: Money
    +pay()
  }
  class Customer {
    +name: String
    +email: String
  }
  class LineItem {
    +sku: String
    +qty: int
  }
  Customer "1" --> "*" Order : places
  Order *-- LineItem : contains
```

---

## Data model

```mermaid
erDiagram
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE_ITEM : contains
  CUSTOMER {
    string name
    string email
  }
  ORDER {
    int id PK
    date placed_at
  }
  LINE_ITEM {
    string sku
    int quantity
  }
```

---

## Still one fence

No scripts, no web view and no separate assets.

---

## Language share

```mermaid
pie title Language share
  "Rust" : 55
  "Python" : 30
  "Other" : 15
```

---

## Build pipeline

```mermaid
flowchart LR
  A[Deck] --> B(Parse)
  B --> C{Validate}
  C -->|pass| D[Render]
  C -->|fail| E[Report]
```
