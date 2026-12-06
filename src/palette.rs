//! Group → theme style: the twelve palette slots.
//!
//! Semantic tokens carry no colors; a slot is a `(kind, modifiers)` pair the
//! editor styles through its theme's `--syn-*` variables. The usable slots
//! were verified against the host renderer (`src/editor/lsp/semantic/index.ts`
//! `TYPE_CLASS`/`MODIFIER_CLASS` + `src/editor/lsp/theme.ts`): kinds missing
//! from the renderer table (`event`, `number`, `string`, `keyword`, …) render
//! invisibly. `variable`/`parameter` are never emitted bare — they are plain
//! in the default themes and get re-hashed per *name* when the built-in
//! "Semantic highlighting" preference is on; the `default-library` modifier
//! keeps them immune (it is in the renderer's `NOT_LOCAL` set) and routes to
//! `--syn-builtin`, which is distinct in the default themes.
//!
//! Slot order front-loads the kinds that are distinct in the default themes
//! (blue function declarations, purple properties, olive annotations); slots
//! 9–11 only differ from their base kind in the bundled Rainbow Code themes,
//! which give every slot its own curated color.

use openidea_plugin::Range;
use openidea_plugin::semantic_tokens::{SemanticToken, TokenKind, TokenModifier};

/// Number of palette slots; the `colors` setting clamps to this.
pub const SLOTS: usize = 12;

/// Default-theme render class per slot: slots whose color falls back to the
/// same `--syn-*` variable in themes that do not override the slot colors
/// (decorator→annotation, namespace→type, static-property→property,
/// builtin-type/builtin-function→builtin). Co-occurring names prefer
/// distinct render classes so they stay visually distinct even outside the
/// bundled Rainbow Code themes. The class id is the representative slot.
pub const RENDER_CLASS: [usize; SLOTS] = [
    0, // function declaration
    1, // property
    2, // annotation
    2, // decorator → --syn-annotation
    4, // constant
    5, // type
    5, // namespace → --syn-type
    7, // function call
    8, // builtin
    1, // static property → --syn-property
    8, // builtin type → --syn-builtin
    8, // builtin function → --syn-builtin
];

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
        7 => SemanticToken::new(range, TokenKind::Function),
        // Distinct in the default themes (--syn-builtin purple); the
        // default-library modifier also shields the variable kind from the
        // IDE's built-in per-name rainbow re-hash.
        8 => SemanticToken::new(range, TokenKind::Variable).modifier(TokenModifier::DefaultLibrary),
        // Colored only by the bundled themes (--syn-static-property falls
        // back to --syn-property elsewhere). `property` is not a rainbow type.
        9 => SemanticToken::new(range, TokenKind::Property).modifier(TokenModifier::Static),
        // Colored only by the bundled themes (--syn-builtin-type and
        // --syn-builtin-function fall back to --syn-builtin elsewhere).
        10 => SemanticToken::new(range, TokenKind::Type).modifier(TokenModifier::DefaultLibrary),
        _ => SemanticToken::new(range, TokenKind::Function).modifier(TokenModifier::DefaultLibrary),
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
