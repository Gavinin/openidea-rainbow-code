//! Group → theme style: the eight palette slots.
//!
//! Semantic tokens carry no colors; a slot is a `(kind, modifiers)` pair the
//! editor styles through its theme's `--syn-*` variables. The usable slots
//! were verified against the host renderer (`src/editor/lsp/semantic/index.ts`
//! `TYPE_CLASS`): kinds missing from that table (`event`, `number`, `string`,
//! `keyword`, …) render invisibly, and `variable`/`parameter` are excluded on
//! purpose — they are unstyled in the default themes and get re-hashed per
//! *name* when the built-in "Semantic highlighting" preference is on, which
//! would break group colors.
//!
//! Slot order front-loads the kinds that are distinct in the default themes
//! (blue function declarations, purple properties, olive annotations); the
//! bundled Rainbow Code themes give every slot its own curated color.

use openidea_plugin::Range;
use openidea_plugin::semantic_tokens::{SemanticToken, TokenKind, TokenModifier};

/// Number of palette slots; the `colors` setting clamps to this.
pub const SLOTS: usize = 8;

/// The token for one palette slot. `slot` wraps modulo [`SLOTS`].
pub fn token(range: Range, slot: usize) -> SemanticToken {
    match slot % SLOTS {
        // Distinct in the default themes first.
        0 => SemanticToken::new(range, TokenKind::Function).modifier(TokenModifier::Declaration),
        1 => SemanticToken::new(range, TokenKind::Property),
        2 => SemanticToken::new(range, TokenKind::Macro),
        3 => SemanticToken::new(range, TokenKind::Decorator),
        4 => SemanticToken::new(range, TokenKind::EnumMember),
        // Plain in the default themes; colored by the bundled themes.
        5 => SemanticToken::new(range, TokenKind::Class),
        6 => SemanticToken::new(range, TokenKind::Namespace),
        _ => SemanticToken::new(range, TokenKind::Function),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::Position;

    fn range() -> Range {
        Range { start: Position { line: 0, character: 0 }, end: Position { line: 0, character: 3 } }
    }

    #[test]
    fn every_slot_is_a_distinct_kind_or_modifier_mix() {
        let tokens: Vec<String> = (0..SLOTS)
            .map(|s| {
                let t = token(range(), s);
                format!("{:?}:{:?}", t.kind, t.modifiers)
            })
            .collect();
        let mut dedup = tokens.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(tokens.len(), dedup.len(), "slots must be pairwise distinct: {tokens:?}");
    }

    #[test]
    fn slot_index_wraps() {
        assert_eq!(token(range(), SLOTS), token(range(), 0));
    }
}
