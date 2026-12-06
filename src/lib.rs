//! Rainbow Code: an OpenIDEA plugin that colors identifiers per file.
//!
//! Identifiers that share a prefix or suffix (`userName`/`userAge`,
//! `fooCount`/`barCount`) form a group and get one color; different groups
//! get different colors. Colors come from the theme: each group maps to one
//! of twelve palette slots (see `palette.rs`), and the bundled Rainbow Code
//! Dark/Light themes give every slot a curated color.

mod group;
mod lang;
mod palette;
mod scan;

use openidea_plugin::semantic_tokens::{Document, SemanticToken, SemanticTokens};
use openidea_plugin::{Error, Invocation, Plugin, Range, host, register_plugin, text};

/// Skip pathological inputs: the provider runs on the editing path with a
/// 50 ms soft budget, and the host caps tokens at 65,536 per document.
const MAX_DOC_BYTES: usize = 1_000_000;
const MAX_TOKENS: usize = 60_000;

#[derive(Default)]
pub struct Main;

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

impl SemanticTokens for Main {
    fn semantic_tokens(&mut self, doc: &Document) -> Vec<SemanticToken> {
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
                palette::token(range, slot)
            })
            .collect()
    }
}

register_plugin!(Main, semantic_tokens);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::Position;
    use openidea_plugin::mock::MockHost;
    use openidea_plugin::semantic_tokens::TokenKind;

    fn doc(language: &str, text: &str) -> Document {
        Document { path: format!("/project/src/main.{language}"), language: language.into(), version: 1, text: text.into() }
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
        let mut plugin = Main;
        let tokens = plugin.semantic_tokens(&doc("rust", "alpha beta"));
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
        let mut plugin = Main;
        // userName/userAge share the prefix `user`; the emoji keeps UTF-16
        // column math honest (one emoji = two UTF-16 units). Compare the
        // (kind, modifiers) signature: several slots share a kind now.
        let text = "let userName = \"🎉\";\nlet userAge = userName;\nlet zebra = 1;";
        let tokens = plugin.semantic_tokens(&doc("rust", text));
        let sig = |t: &SemanticToken| (t.kind, t.modifiers.clone());
        let name_sig = sig(&tokens[0]);
        assert_eq!(sig(&tokens[1]), name_sig, "userAge groups with userName");
        assert_eq!(tokens.iter().filter(|t| sig(t) == name_sig).count(), 3, "userName twice + userAge once");
        assert_ne!(sig(&tokens[3]), name_sig, "unrelated singleton probes a free slot");
        // userAge starts after `let ` = 4 ASCII columns on line 1.
        assert_eq!(tokens[1].range.start, Position { line: 1, character: 4 });
    }

    #[test]
    fn skips_keywords_strings_and_comments() {
        let _host = MockHost::install();
        let mut plugin = Main;
        let tokens = plugin.semantic_tokens(&doc("python", "def f(x):\n  # invisible\n  return \"gone\" + x\n"));
        let kinds: Vec<_> = tokens.iter().map(|t| (t.range.start.line, t.range.start.character)).collect();
        // Only `f` and the two `x`s survive.
        assert_eq!(kinds, [(0, 4), (0, 6), (2, 18)]);
    }

    #[test]
    fn skips_unsupported_languages() {
        let _host = MockHost::install();
        let mut plugin = Main;
        assert!(plugin.semantic_tokens(&doc("plaintext", "hello world")).is_empty());
    }

    #[test]
    fn unicode_script_region_does_not_panic() {
        // Registry review repro (0.2.0): the `</script` probe sliced through
        // `名` and panicked instead of returning tokens.
        let _host = MockHost::install().with_capabilities(&["editor.read"]);
        let mut plugin = Main;
        let tokens = plugin.semantic_tokens(&doc("html", "<script>const 名称 = 1;</script>"));
        assert_eq!(tokens.len(), 4); // script, const, 名称, script
    }

    #[test]
    fn yaml_empty_list_item_does_not_panic() {
        // Registry review repro (0.2.0): `- ` at end of line indexed past the
        // line end.
        let _host = MockHost::install().with_capabilities(&["editor.read"]);
        let mut plugin = Main;
        let tokens = plugin.semantic_tokens(&doc("yaml", "items:\n  - \n"));
        assert_eq!(tokens.len(), 1); // only `items`
    }

    #[test]
    fn skips_oversized_documents() {
        let _host = MockHost::install();
        let mut plugin = Main;
        let big = Document {
            path: "/project/big.rs".into(),
            language: "rust".into(),
            version: 1,
            text: "x".repeat(MAX_DOC_BYTES + 1),
        };
        assert!(plugin.semantic_tokens(&big).is_empty());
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
        let mut plugin = Main;
        assert!(plugin.semantic_tokens(&doc("rust", "alpha beta")).is_empty());
    }

    #[test]
    fn token_kinds_stay_inside_the_visible_set() {
        // Kinds outside the renderer's table would be invisible; the palette
        // must never produce them. `variable` appears only with the
        // default-library modifier (builtin slot, immune to the IDE's
        // built-in rainbow re-hash); bare variables and parameters never.
        let _host = MockHost::install();
        let mut plugin = Main;
        let tokens = plugin.semantic_tokens(&doc("go", "package p\nfunc alphaOne() { var betaTwo = alphaOne() }\n"));
        for t in &tokens {
            assert_ne!(t.kind, TokenKind::Parameter);
            if t.kind == TokenKind::Variable {
                assert!(t.modifiers.contains(&openidea_plugin::semantic_tokens::TokenModifier::DefaultLibrary));
            }
        }
    }
}
