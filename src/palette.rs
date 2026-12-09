//! Group → theme style: the nineteen palette slots.
//!
//! Semantic tokens carry no colors; a slot is a `(kind, modifiers)` pair the
//! editor styles through its theme's `--syn-*` variables. The usable slots
//! were verified against the host renderer (`src/editor/lsp/semantic/index.ts`
//! `TYPE_CLASS`/`MODIFIER_CLASS` + `src/editor/lsp/theme.ts`): kinds missing
//! from the renderer table (`event`, `number`, `string`, `keyword`, …) render
//! no base class, which the modifier-only slots 12/17/18 exploit on purpose.
//!
//! Nineteen is the platform's cross-language ceiling: the renderer has 13
//! addressable targets for standard LSP names, and the modifier table plus six
//! renderer-known non-LSP names (`self-parameter`, `self-keyword`, `global`,
//! `escape-sequence`, `byte-string`, `format-specifier`) add six more. The
//! SDK's `TokenKind`/`TokenModifier` enums are closed subsets of those names,
//! so the palette emits plain strings and `lib.rs` exports the semantic world
//! by hand (see the raw-token bridge there).
//!
//! Slot order front-loads the kinds that are distinct in the default themes
//! (blue function declarations, purple properties, olive annotations, violet
//! self, orange keywords). Slots 5/7/10/16 are muted greys there; the bundled
//! Rainbow Code themes give all nineteen slots their own color.
//!
//! Language hooks that touch our combinations (verified in the IDE sources):
//! - Java (`semantic/java/index.ts`) strips every `default-library` class, so
//!   the builtin-family slots 8/14/15 collapse to plain grey. [`target`]
//!   re-points them at the Java alias names (`enum`/`type-parameter`/
//!   `interface`), whose `cm-sem-java-*` classes theme.ts styles from
//!   `--syn-java-enum`/`-type-parameter`/`-interface` — the bundled themes
//!   alias those to the same colors.
//! - Go adds `cm-sem-global` to `variable+static`; the escape/bytes/format
//!   slots use the invisible `event` kind so the modifier class alone paints.
//! - Python remaps syntax-tree-known variables to `python-*` classes
//!   (locals keep the IDE's own colors — a host behavior, not a bug here).
//! - Kotlin appends `cm-sem-kotlin-enum-entry` to enum members; theme.ts
//!   falls back to `--syn-constant`, so the slot holds where themes do not
//!   define `--syn-kotlin-enum-entry` (the bundled themes do not).
//! - JavaScript adds js-* classes only for `method`/`interface`/`type`/
//!   `typeParameter` kinds, which the palette never emits.

/// Number of palette slots; the `colors` setting clamps to this.
pub const SLOTS: usize = 19;

/// One slot: token type name plus modifier names, both kebab-case as they
/// cross the WIT wire (the host camelCases them before the renderer sees
/// them: `default-library` → `defaultLibrary`, `self-parameter` →
/// `selfParameter`, …).
///
/// The default-theme target of each slot (which `--syn-*` variable a default
/// theme resolves it to) is documented per entry; ✓ marks targets that are
/// visibly distinct from every earlier slot in the default themes.
pub const SLOT: [(&str, &[&str]); SLOTS] = [
    // 0: blue — function declarations (jetBrains `function` w/ declaration)
    ("function", &["declaration"]),
    // 1: pink — properties
    ("property", &[]),
    // 2: olive — macros / annotations
    ("macro", &[]),
    // 3: violet — self/cls parameters (non-LSP name; renderer maps it to
    //    `--syn-self`)
    ("self-parameter", &[]),
    // 4: pink + italic — enum members (constant style)
    ("enum-member", &[]),
    // 5: grey — class names
    ("class", &[]),
    // 6: orange — self/this keywords (non-LSP name; renderer maps it to
    //    `--syn-keyword`)
    ("self-keyword", &[]),
    // 7: grey — function calls
    ("function", &[]),
    // 8: lavender grey — library variables; `default-library` keeps the kind
    //    immune to the IDE's per-name rainbow re-hash (it is in the
    //    renderer's NOT_LOCAL set)
    ("variable", &["default-library"]),
    // 9: olive — decorators (same hue as macro in the default themes; the
    //    bundled themes split them)
    ("decorator", &[]),
    // 10: plain foreground — namespaces
    ("namespace", &[]),
    // 11: plain + italic — parameters; `static` blocks the rainbow re-hash
    ("parameter", &["static"]),
    // 12: green — byte strings (non-LSP modifier name; the invisible `event`
    //     kind leaves the modifier's class alone). `static` keeps Go's hook
    //     from adding `cm-sem-global`.
    ("event", &["byte-string", "static"]),
    // 13: pink + italic — static properties
    ("property", &["static"]),
    // 14: lavender grey — library types
    ("type", &["default-library"]),
    // 15: lavender grey — library functions
    ("function", &["default-library"]),
    // 16: plain — globals; the `global` modifier (non-LSP name) blocks the
    //     rainbow re-hash and maps to `--syn-global`
    ("variable", &["global"]),
    // 17: orange — escape sequences (non-LSP modifier name)
    ("event", &["escape-sequence", "static"]),
    // 18: orange — format placeholders (non-LSP modifier name)
    ("event", &["format-specifier", "static"]),
];

/// Per-slot override for Java: the Java language hook strips every
/// `default-library` class, collapsing the builtin-family slots to plain
/// grey. These aliases keep nineteen distinct targets in Java files; the
/// bundled themes color `--syn-java-enum`/`-type-parameter`/`-interface`
/// identically to slots 8/14/15.
const JAVA_ALIAS: [(usize, &str, &[&str]); 3] = [
    (8, "enum", &[]),
    (14, "type-parameter", &[]),
    (15, "interface", &[]),
];

/// Default-theme render class per slot: slots whose color falls back to the
/// same `--syn-*` variable in themes that do not override the slot colors
/// (decorator→annotation, class→function-call→namespace→global greys,
/// builtin-family lavenders, escape→python-format oranges). Co-occurring
/// names prefer distinct render classes so they stay visually distinct on
/// such themes. The class id is the representative slot.
pub const RENDER_CLASS: [usize; SLOTS] = [
    0,  // function declaration
    1,  // property
    2,  // macro → --syn-annotation
    3,  // self parameter → --syn-self
    4,  // enum member → --syn-constant
    5,  // class → --syn-type
    6,  // self keyword → --syn-keyword
    5,  // function call → --syn-function-call (grey like class)
    8,  // builtin variable
    2,  // decorator → --syn-decorator
    5,  // namespace → --syn-namespace (grey)
    11, // parameter+static (grey + italic)
    12, // byte string → --syn-python-bytes
    4,  // static property → --syn-static-property
    8,  // builtin type → --syn-builtin-type
    8,  // builtin function → --syn-builtin-function
    5,  // global → --syn-global (grey)
    6,  // escape → --syn-escape (orange)
    6,  // format specifier → --syn-python-format (orange)
];

/// The `(kind, modifiers)` pair for one palette slot in a document of the
/// given language. `slot` wraps modulo [`SLOTS`].
pub fn target(slot: usize, language: &str) -> (&'static str, &'static [&'static str]) {
    let slot = slot % SLOTS;
    if language == "java" {
        for (alias_slot, kind, modifiers) in JAVA_ALIAS {
            if alias_slot == slot {
                return (kind, modifiers);
            }
        }
    }
    let (kind, modifiers) = SLOT[slot];
    (kind, modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_is_a_distinct_kind_or_modifier_mix() {
        let mut sigs: Vec<String> = SLOT.iter().map(|(k, m)| format!("{k}:{m:?}")).collect();
        let mut dedup = sigs.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(sigs.len(), dedup.len(), "slots must be pairwise distinct: {sigs:?}");
    }

    #[test]
    fn java_aliases_replace_only_the_builtin_slots() {
        assert_eq!(target(8, "java"), ("enum", &[][..]));
        assert_eq!(target(14, "java"), ("type-parameter", &[][..]));
        assert_eq!(target(15, "java"), ("interface", &[][..]));
        for slot in [0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 16, 17, 18] {
            assert_eq!(target(slot, "java"), SLOT[slot], "slot {slot} has no Java alias");
        }
        // Other languages keep the builtin family.
        assert_eq!(target(8, "go"), SLOT[8]);
        assert_eq!(target(14, "python"), SLOT[14]);
    }

    #[test]
    fn slot_index_wraps() {
        assert_eq!(target(SLOTS, "rust"), SLOT[0]);
    }

    #[test]
    fn render_classes_point_at_valid_slots() {
        for (slot, class) in RENDER_CLASS.iter().enumerate() {
            assert!(*class < SLOTS, "slot {slot}: render class {class} out of range");
        }
    }

    #[test]
    fn variable_and_parameter_are_never_bare() {
        // Bare variable/parameter kinds are unstyled in the default themes
        // and get re-hashed per name when the built-in Semantic highlighting
        // is on; every slot using them must carry a shielding modifier.
        for (slot, (kind, modifiers)) in SLOT.iter().enumerate() {
            if *kind == "variable" {
                assert!(
                    modifiers.contains(&"default-library") || modifiers.contains(&"global"),
                    "slot {slot}: bare variable"
                );
            }
            if *kind == "parameter" {
                assert!(modifiers.contains(&"static"), "slot {slot}: bare parameter");
            }
        }
    }
}
