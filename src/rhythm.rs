//! Deterministic narrative-rhythm linter for agent-authored decks.
//!
//! Rules are structural and stable so `deck check --rhythm --json` can gate generated decks.

use crate::deck::{Deck, Slide};
use serde_json::{Value, json};

/// One rhythm finding with a stable rule id, JSON pointer and fix hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule_id: &'static str,
    pub severity: &'static str,
    pub slide: usize,
    pub pointer: String,
    pub message: String,
    pub fix_hint: &'static str,
}

impl Finding {
    pub fn to_json(&self) -> Value {
        json!({
            "rule_id": self.rule_id,
            "severity": self.severity,
            "slide": self.slide,
            "json_pointer": self.pointer,
            "message": self.message,
            "fix_hint": self.fix_hint,
        })
    }
}

/// Returns the slide layouts inspected for repetition (cover/end/section are structural).
fn body_kind(slide: &Slide) -> Option<&'static str> {
    match slide {
        Slide::Cover { .. } | Slide::Section { .. } | Slide::End { .. } => None,
        other => Some(other.kind()),
    }
}

/// Runs the narrative rhythm rules over a loaded deck.
pub fn analyze(deck: &Deck) -> Vec<Finding> {
    let mut out = Vec::new();
    let slides = deck.slides;
    // Rule 1: three or more consecutive body slides with the same layout.
    let mut start = 0usize;
    while start < slides.len() {
        let Some(kind) = body_kind(&slides[start]) else {
            start += 1;
            continue;
        };
        let mut end = start + 1;
        while end < slides.len() && body_kind(&slides[end]) == Some(kind) {
            end += 1;
        }
        let run = end - start;
        if run >= 3 {
            let slide_number = end; // 1-based index of the third slide in the run
            out.push(Finding {
                rule_id: "rhythm/consecutive_layout",
                severity: "warning",
                slide: slide_number,
                pointer: format!("/slides/{}", slide_number - 1),
                message: format!(
                    "{run} consecutive '{kind}' slides; vary the rhythm with 'split', 'diagram', 'quote' or 'table'"
                ),
                fix_hint: "break the run by converting one slide to another layout",
            });
        }
        start = end;
    }
    // Rule 2: close with a deliberate end slide.
    if let Some(last) = slides.last() {
        if last.kind() != "end" {
            let slide_number = slides.len();
            out.push(Finding {
                rule_id: "rhythm/missing_closing",
                severity: "warning",
                slide: slide_number,
                pointer: format!("/slides/{}", slide_number - 1),
                message: "the deck does not close with an `end` slide".into(),
                fix_hint: "append an `end` slide (or replace the last slide with one)",
            });
        }
    }
    out
}

/// Also used by `deck budgets --json` and docs.
pub fn rule_ids() -> &'static [&'static str] {
    &["rhythm/consecutive_layout", "rhythm/missing_closing"]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck_from(text: &str) -> &'static Deck {
        let deck = Deck::parse(text).expect("test deck parses");
        Box::leak(Box::new(deck))
    }

    #[test]
    fn three_consecutive_bullets_are_flagged_with_pointer() {
        let deck = deck_from(
            r#"{"version":1,"title":"T","slides":[
                {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"},
                {"type":"bullets","kicker":"K","title":"One","items":[{"term":"a","desc":"b"}]},
                {"type":"bullets","kicker":"K","title":"Two","items":[{"term":"a","desc":"b"}]},
                {"type":"bullets","kicker":"K","title":"Three","items":[{"term":"a","desc":"b"}]},
                {"type":"end","title":["End"],"lead":"L","url":"u"}
            ]}"#,
        );
        let findings = analyze(deck);
        let bullet = findings
            .iter()
            .find(|f| f.rule_id == "rhythm/consecutive_layout")
            .expect("consecutive layout finding");
        assert_eq!(bullet.pointer, "/slides/3");
        assert!(bullet.message.contains("3 consecutive 'bullets'"));
        assert!(
            findings
                .iter()
                .all(|f| f.rule_id != "rhythm/missing_closing")
        );
    }

    #[test]
    fn closing_and_clean_decks_report_nothing() {
        let clean = deck_from(
            r#"{"version":1,"title":"T","slides":[
                {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"},
                {"type":"bullets","kicker":"K","title":"One","items":[{"term":"a","desc":"b"}]},
                {"type":"quote","kicker":"K","quote":["Q"],"author":"A","note":""},
                {"type":"end","title":["End"],"lead":"L","url":"u"}
            ]}"#,
        );
        assert!(analyze(clean).is_empty());
        let unclosed = deck_from(
            r#"{"version":1,"title":"T","slides":[
                {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"},
                {"type":"statement","lines":["Line"],"note":""}
            ]}"#,
        );
        let findings = analyze(unclosed);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].rule_id, "rhythm/missing_closing");
        assert_eq!(findings[0].pointer, "/slides/1");
    }
}
