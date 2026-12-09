//! Rainbow Code: an OpenIDEA plugin that colors identifiers per file.
//!
//! Identifiers that share a prefix or suffix (`userName`/`userAge`,
//! `fooCount`/`barCount`) form a group and get one color; different groups
//! get different colors. Colors come from the active theme: each group maps
//! to one of nineteen palette slots (see `palette.rs`).

mod group;
mod lang;
mod palette;
mod scan;

use openidea_plugin::Range;
use openidea_plugin::semantic_tokens::Document;
use openidea_plugin::{Error, Invocation, Plugin, host, register_plugin, text};

/// Skip pathological inputs: the provider runs on the editing path with a
/// 50 ms soft budget, and the host caps tokens at 65,536 per document.
const MAX_DOC_BYTES: usize = 1_000_000;
const MAX_TOKENS: usize = 60_000;

#[derive(Default)]
pub struct Main;

/// One identifier occurrence as a raw semantic token: the range plus the
/// kebab-case type/modifier names of its palette slot. Kept as plain data
/// (instead of the SDK's closed `TokenKind`/`TokenModifier` enums) because
/// the platform ceiling of nineteen slots needs renderer-known names the
/// enums do not carry (`self-parameter`, `global`, `byte-string`, …). The
/// WIT wire format is a free string per name; the host camelCases them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawToken {
    pub range: Range,
    pub kind: &'static str,
    pub modifiers: &'static [&'static str],
}

/// User settings (`[contributes.settings]`), read per call so changes apply
/// with the next re-highlight.
struct Config {
    enabled: bool,
    colors: usize,
    min_word: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self { enabled: true, colors: palette::SLOTS, min_word: 2 }
    }
}

impl Config {
    fn load() -> Self {
        Self::from_values(
            host::setting_bool("enabled"),
            host::setting("colors").and_then(|v| v.trim().parse().ok()),
            host::setting("minWordLength").and_then(|v| v.trim().parse().ok()),
        )
    }

    fn from_values(enabled: Option<bool>, colors: Option<usize>, min_word: Option<usize>) -> Self {
        let mut cfg = Self::default();
        if let Some(enabled) = enabled {
            cfg.enabled = enabled;
        }
        if let Some(colors) = colors {
            cfg.colors = colors.clamp(2, palette::SLOTS);
        }
        if let Some(min_word) = min_word {
            cfg.min_word = min_word.clamp(1, 4);
        }
        cfg
    }
}

/// The semantic tokens of one document: scan, group, slot. Free function so
/// native tests exercise exactly what the WASM export ships.
fn semantic_tokens(doc: &Document) -> Vec<RawToken> {
    let cfg = Config::load();
    if !cfg.enabled || doc.text.len() > MAX_DOC_BYTES {
        return Vec::new();
    }
    // Unsupported language: emit no tokens rather than wrong ones.
    let Some(spec) = lang::spec(&doc.language) else {
        return Vec::new();
    };
    let spans = scan::identifiers(&doc.text, spec);
    if spans.len() > MAX_TOKENS {
        return Vec::new();
    }
    group::assign(&doc.text, &spans, cfg.colors, cfg.min_word)
        .colored
        .into_iter()
        .map(|(span, slot)| {
            let range = Range {
                start: text::position(&doc.text, span.start),
                end: text::position(&doc.text, span.end),
            };
            let (kind, modifiers) = palette::target(slot, &doc.language);
            RawToken { range, kind, modifiers }
        })
        .collect()
}

impl Plugin for Main {
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "identifier-count" => {
                let editor = ctx.editor().ok_or("no file is open")?;
                let language = editor.language();
                let text = editor.document()?.text;
                match lang::spec(&language) {
                    Some(spec) => {
                        let count = scan::identifiers(&text, spec).len();
                        Ok(Some(format!("{count} identifiers in {}", editor.path())))
                    }
                    None => Ok(Some(format!("{language} is not supported by Rainbow Code"))),
                }
            }
            _ => Err(format!("unknown command {id}").into()),
        }
    }
}

register_plugin!(Main);

// The semantic-tokens world, exported by hand. The SDK's `SemanticTokens`
// trait funnels tokens through its closed kind/modifier enums, which cannot
// name six of the nineteen palette slots (`self-parameter`, `self-keyword`,
// `global`, `escape-sequence`, `byte-string`, `format-specifier`); the WIT
// record itself carries free strings, so the guest below forwards the raw
// names directly. This is the same export path `register_plugin!` uses for
// the trait-based route — `semantic_bindings` and the export macro are
// `#[doc(hidden)] pub` in the SDK, so an SDK upgrade surfaces here as a
// compile error, never as silent drift.
#[cfg(target_arch = "wasm32")]
const _: () = {
    use openidea_plugin::semantic_bindings::exports::openidea::plugin::semantic_tokens_provider as sem;
    use openidea_plugin::bindings::openidea::plugin::types as types;

    struct Component;

    impl sem::Guest for Component {
        fn semantic_tokens(doc: sem::Document) -> Vec<sem::SemanticToken> {
            let doc = Document { path: doc.path, language: doc.language, version: doc.version, text: doc.text };
            semantic_tokens(&doc)
                .into_iter()
                .map(|t| {
                    let position = |p: openidea_plugin::Position| types::Position { line: p.line, character: p.character };
                    sem::SemanticToken {
                        range: sem::Range {
                            start: position(t.range.start),
                            end: position(t.range.end),
                        },
                        kind: t.kind.into(),
                        modifiers: t.modifiers.iter().map(|m| (*m).into()).collect(),
                    }
                })
                .collect()
        }
    }

    openidea_plugin::semantic_bindings::__export_semantic_tokens_world!(Component with_types_in openidea_plugin::semantic_bindings);
};

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::Position;
    use openidea_plugin::mock::MockHost;

    fn doc(language: &str, text: &str) -> Document {
        Document { path: format!("/project/src/main.{language}"), language: language.into(), version: 1, text: text.into() }
    }

    fn sig(t: &RawToken) -> (&str, &[&str]) {
        (t.kind, t.modifiers)
    }

    #[test]
    fn counts_identifiers_in_the_active_file() {
        let host = MockHost::install().with_capabilities(&["editor.read"]);
        host.open_editor("/project/src/main.rs", "rust", "let total = total + 1;\n", &[]);
        let out = Main.run_command("identifier-count", &host.invocation(), None).unwrap();
        // `let` is a keyword; `total` appears twice.
        assert_eq!(out.as_deref(), Some("2 identifiers in /project/src/main.rs"));
    }

    #[test]
    fn reports_unsupported_languages() {
        let host = MockHost::install().with_capabilities(&["editor.read"]);
        host.open_editor("/project/notes.md", "markdown", "# hi\n", &[]);
        let out = Main.run_command("identifier-count", &host.invocation(), None).unwrap();
        assert_eq!(out.as_deref(), Some("markdown is not supported by Rainbow Code"));
    }

    #[test]
    fn emits_tokens_with_utf16_ranges() {
        let _host = MockHost::install();
        let tokens = semantic_tokens(&doc("rust", "alpha beta"));
        assert_eq!(tokens.len(), 2);
        assert_eq!(
            tokens[0].range,
            Range { start: Position { line: 0, character: 0 }, end: Position { line: 0, character: 5 } }
        );
        assert_eq!(
            tokens[1].range,
            Range { start: Position { line: 0, character: 6 }, end: Position { line: 0, character: 10 } }
        );
    }

    #[test]
    fn same_group_one_color_across_lines_and_emoji() {
        let _host = MockHost::install();
        // userName/userAge share the prefix `user`; the emoji keeps UTF-16
        // column math honest (one emoji = two UTF-16 units). Compare the
        // (kind, modifiers) signature: several slots share a kind.
        let text = "let userName = \"🎉\";\nlet userAge = userName;\nlet zebra = 1;";
        let tokens = semantic_tokens(&doc("rust", text));
        let name_sig = sig(&tokens[0]);
        assert_eq!(sig(&tokens[1]), name_sig, "userAge groups with userName");
        assert_eq!(tokens.iter().filter(|t| sig(t) == name_sig).count(), 3, "userName twice + userAge once");
        assert_ne!(sig(&tokens[3]), name_sig, "unrelated singleton probes a free slot");
        // userAge starts after `let ` = 4 ASCII columns on line 1.
        assert_eq!(tokens[1].range.start, Position { line: 1, character: 4 });
    }

    #[test]
    fn java_uses_alias_slots_for_the_builtin_family() {
        // In Java the builtin-family slots become enum / type-parameter /
        // interface (the Java hook strips default-library classes).
        let _host = MockHost::install();
        let tokens = semantic_tokens(&doc("java", "alphaOne betaTwo"));
        for t in &tokens {
            assert!(
                t.kind != "variable" && t.kind != "type" && t.kind != "function",
                "Java hook strips default-library; aliases carry the color: {t:?}"
            );
        }
        // A non-Java document may use the builtin family directly.
        let go = semantic_tokens(&doc("go", "alphaOne betaTwo"));
        assert!(!go.is_empty());
    }

    #[test]
    fn skips_keywords_strings_and_comments() {
        let _host = MockHost::install();
        let tokens = semantic_tokens(&doc("python", "def f(x):\n  # invisible\n  return \"gone\" + x\n"));
        let positions: Vec<_> = tokens.iter().map(|t| (t.range.start.line, t.range.start.character)).collect();
        // Only `f` and the two `x`s survive.
        assert_eq!(positions, [(0, 4), (0, 6), (2, 18)]);
    }

    #[test]
    fn skips_unsupported_languages() {
        let _host = MockHost::install();
        assert!(semantic_tokens(&doc("plaintext", "hello world")).is_empty());
    }

    #[test]
    fn unicode_script_region_does_not_panic() {
        // Registry review repro (0.2.0): the `</script` probe sliced through
        // `名` and panicked instead of returning tokens.
        let _host = MockHost::install().with_capabilities(&["editor.read"]);
        let tokens = semantic_tokens(&doc("html", "<script>const 名称 = 1;</script>"));
        assert_eq!(tokens.len(), 4); // script, const, 名称, script
    }

    #[test]
    fn yaml_empty_list_item_does_not_panic() {
        // Registry review repro (0.2.0): `- ` at end of line indexed past the
        // line end.
        let _host = MockHost::install().with_capabilities(&["editor.read"]);
        let tokens = semantic_tokens(&doc("yaml", "items:\n  - \n"));
        assert_eq!(tokens.len(), 1); // only `items`
    }

    #[test]
    fn skips_oversized_documents() {
        let _host = MockHost::install();
        let big = Document {
            path: "/project/big.rs".into(),
            language: "rust".into(),
            version: 1,
            text: "x".repeat(MAX_DOC_BYTES + 1),
        };
        assert!(semantic_tokens(&big).is_empty());
    }

    #[test]
    fn config_parsing_and_clamps() {
        let cfg = Config::from_values(None, None, None);
        assert!((cfg.enabled, cfg.colors, cfg.min_word) == (true, palette::SLOTS, 2));
        let cfg = Config::from_values(Some(false), Some(99), Some(0));
        assert!((cfg.enabled, cfg.colors, cfg.min_word) == (false, palette::SLOTS, 1));
    }

    #[test]
    fn disabled_config_emits_nothing() {
        let host = MockHost::install();
        host.set_setting("enabled", "false");
        assert!(semantic_tokens(&doc("rust", "alpha beta")).is_empty());
    }

    #[test]
    fn kinds_stay_inside_the_visible_set() {
        // Kinds outside the renderer's TYPE_CLASS table would be invisible;
        // only `event` may appear (its modifier-only slots rely on the
        // invisible base). `variable` appears only with a shielding modifier,
        // `parameter` only with `static`.
        let _host = MockHost::install();
        let tokens = semantic_tokens(&doc("go", "package p\nfunc alphaOne() { var betaTwo = alphaOne() }\n"));
        for t in &tokens {
            assert!(t.kind != "parameter" || t.modifiers.contains(&"static"));
            if t.kind == "variable" {
                assert!(
                    t.modifiers.contains(&"default-library") || t.modifiers.contains(&"global"),
                    "bare variable would be unstyled / re-hashed per name"
                );
            }
            if t.kind == "event" {
                assert!(t.modifiers.len() >= 1, "event's base class is invisible; a modifier must paint it");
            }
        }
    }
}
