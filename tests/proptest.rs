//! Property-based contract fuzzing: generated decks must never panic the loader or layout audit.

use proptest::prelude::*;
use rune_deck::contract;
use rune_deck::deck::Deck;

fn short_word() -> impl Strategy<Value = String> {
    "[A-Za-z0-9][A-Za-z0-9 -]{0,10}".prop_map(|s| s.trim().to_string())
}

fn slide() -> impl Strategy<Value = serde_json::Value> {
    prop_oneof![
        short_word().prop_map(|title| serde_json::json!({
            "type": "cover", "kicker": "K", "title": [title], "lead": "L", "meta": "M"
        })),
        prop::collection::vec(short_word(), 1..3).prop_map(|lines| serde_json::json!({
            "type": "statement", "lines": lines, "note": ""
        })),
        prop::collection::vec((short_word(), short_word()), 1..5).prop_map(|items| serde_json::json!({
            "type": "bullets", "kicker": "K", "title": "List",
            "items": items.into_iter().map(|(term, desc)| serde_json::json!({"term": term, "desc": desc})).collect::<Vec<_>>()
        })),
        (
            prop::collection::vec((short_word(), 0.0f64..1000.0), 2..6),
            prop_oneof![Just("code"), Just("mermaid")],
            short_word(),
        )
            .prop_map(|(bars, right, title)| {
                let bars = bars
                    .into_iter()
                    .map(|(label, value)| serde_json::json!({"label": label, "value": value}))
                    .collect::<Vec<_>>();
                let right = if right == "code" {
                    serde_json::json!({"type": "code", "lang": "rust", "code": ["fn f() {}"]})
                } else {
                    serde_json::json!({"type": "mermaid", "source": "flowchart LR\n A --> B"})
                };
                serde_json::json!({
                    "type": "split", "kicker": "K", "title": title, "ratio": "50:50",
                    "left": {"type": "bars", "items": bars}, "right": right, "note": ""
                })
            }),
        prop::collection::vec((short_word(), 0.0f64..100.0), 2..5).prop_map(|items| serde_json::json!({
            "type": "donut", "kicker": "K", "title": "Share",
            "items": items.into_iter().map(|(label, value)| serde_json::json!({"label": label, "value": value})).collect::<Vec<_>>(),
            "note": ""
        })),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn generated_decks_never_panic_the_contract(slides in prop::collection::vec(slide(), 1..5)) {
        let text = serde_json::json!({"version": 1, "title": "Generated", "slides": slides}).to_string();
        if let Ok(deck) = Deck::parse(&text) {
            let deck: &'static Deck = Box::leak(Box::new(deck));
            let violations = contract::violations(deck);
            for violation in violations {
                prop_assert!(violation.slide <= deck.slides.len());
                prop_assert!(!violation.message.is_empty());
                prop_assert!(!violation.pointer.contains("NaN"));
            }
        }
    }

    #[test]
    fn arbitrary_json_never_panics_the_parser(text in "\\PC{0,200}") {
        let _ = Deck::parse(&text);
    }
}
