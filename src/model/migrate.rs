//! Schema migration helpers.

use crate::deck::Deck;

/// Rewrites deck text at the current schema version in canonical field order.
pub fn migrate_source(source: &str) -> Result<String, String> {
    Deck::canonical(source)
}
