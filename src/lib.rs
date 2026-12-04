//! Rainbow Code: an OpenIDEA plugin that colors identifiers per file.
//!
//! Identifiers that share a prefix or suffix (`userName`/`userAge`,
//! `fooCount`/`barCount`) form a group and get one color; different groups
//! get different colors, assigned deterministically by hashing the group key.
//!
//! Colors are **pushed** as `set-styled` decorations (API 1.17), which carry
//! their own `#rrggbb` foreground (see `palette.rs`). The push model is what
//! makes install-time work: open editors are decorated from `activate()`,
//! instead of waiting for the editor to ask for tokens after an edit (the
//! semantic-tokens pull model never re-asks documents that were open before
//! the plugin loaded).

mod group;
mod lang;
mod palette;
mod scan;

use std::collections::HashMap;

use openidea_plugin::{
    Context, DecorationColors, Error, Event, EventKind, Invocation, Plugin, Range, StyledDecoration,
    SubscriptionOptions, host, register_plugin, text,
};

/// Skip pathological inputs.
const MAX_DOC_BYTES: usize = 1_000_000;
/// The host accepts at most 10,000 decoration items per file; a file with
/// more identifiers is left plain rather than half-colored.
const MAX_DECORATIONS: usize = 10_000;
/// Editor decoration set id (replaced wholesale per push).
const SET: &str = "rainbow";
/// Quiet window for `document-changed` deliveries.
const DEBOUNCE_MS: u32 = 250;

#[derive(Default)]
pub struct Main {
    /// path → content/config fingerprint of the last push, to skip redundant
    /// work. Lost on idle reclaim, which just means one re-push afterwards.
    pushed: HashMap<String, u64>,
}

/// User settings (`[contributes.settings]`), read per sync so changes apply
/// with the next push (the `settings-changed` event triggers one).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Config {
    enabled: bool,
    colors: usize,
    min_word: usize,
    palette: palette::Mode,
}

impl Default for Config {
    fn default() -> Self {
        Self { enabled: true, colors: 6, min_word: 2, palette: palette::Mode::Dark }
    }
}

impl Config {
    fn load() -> Self {
        Self::from_values(
            host::setting_bool("enabled"),
            host::setting("colors").and_then(|v| v.trim().parse().ok()),
            host::setting("minWordLength").and_then(|v| v.trim().parse().ok()),
            host::setting_string("palette").as_deref(),
        )
    }

    fn from_values(
        enabled: Option<bool>,
        colors: Option<usize>,
        min_word: Option<usize>,
        palette: Option<&str>,
    ) -> Self {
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
        cfg.palette = palette::Mode::parse(palette);
        cfg
    }
}

/// Content+config fingerprint of a push; only changes trigger a re-push.
fn fingerprint(text: &str, cfg: &Config) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |b: u8| {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    text.bytes().for_each(&mut mix);
    mix(cfg.enabled as u8);
    mix(cfg.colors as u8);
    mix(cfg.min_word as u8);
    mix(cfg.palette as u8);
    h
}

/// The decorations one document should show right now (empty = plain file).
fn decorations(cfg: &Config, language: &str, text: &str) -> Vec<StyledDecoration> {
    if !cfg.enabled || text.len() > MAX_DOC_BYTES {
        return Vec::new();
    }
    // Unsupported language: no items rather than wrong ones.
    let Some(spec) = lang::spec(language) else {
        return Vec::new();
    };
    let spans = scan::identifiers(text, spec);
    if spans.len() > MAX_DECORATIONS {
        return Vec::new();
    }
    group::assign(text, &spans, cfg.colors, cfg.min_word)
        .colored
        .into_iter()
        .map(|(span, slot)| StyledDecoration {
            range: Range {
                start: text::position(text, span.start),
                end: text::position(text, span.end),
            },
            style: String::new(),
            hover: None,
            after: None,
            markdown_hover: None,
            colors: Some(DecorationColors {
                foreground: Some(cfg.palette.color(slot).to_owned()),
                background: None,
            }),
        })
        .collect()
}

/// Current buffer text of an open document (unsaved edits included), or
/// `None` when the file is outside every open project.
fn open_document_text(path: &str) -> Option<String> {
    let project = host::project_of(path)?;
    project.document(path).ok().map(|doc| doc.text)
}

/// `/…` (POSIX) or `C:/…`/`C:\…` (Windows).
fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || (path.len() >= 3 && path.as_bytes()[1] == b':')
}

impl Main {
    /// Push the current colors of one path (or clear them when the file
    /// should be plain: closed, unsupported, oversized, or coloring off).
    fn sync_path(&mut self, path: &str) {
        let cfg = Config::load();
        let language = host::open_editors()
            .ok()
            .and_then(|editors| editors.into_iter().find(|e| e.path == path).map(|e| e.language));
        let text = open_document_text(path);
        match (language, text) {
            (Some(language), Some(text)) => self.repush(&cfg, path, &language, &text),
            // Not open (anymore) or unreadable: make sure nothing lingers.
            _ => self.clear(path),
        }
    }

    /// Re-push every open editor and drop sets of files no longer open.
    fn sync_all(&mut self) {
        let cfg = Config::load();
        let Ok(editors) = host::open_editors() else {
            return;
        };
        let stale: Vec<String> = self
            .pushed
            .keys()
            .filter(|p| !editors.iter().any(|e| &e.path == *p))
            .cloned()
            .collect();
        for path in stale {
            self.clear(&path);
        }
        for editor in editors {
            if let Some(text) = open_document_text(&editor.path) {
                self.repush(&cfg, &editor.path, &editor.language, &text);
            }
        }
    }

    fn repush(&mut self, cfg: &Config, path: &str, language: &str, text: &str) {
        let items = decorations(cfg, language, text);
        if items.is_empty() {
            self.clear(path);
            return;
        }
        let key = fingerprint(text, cfg);
        if self.pushed.get(path) == Some(&key) {
            return;
        }
        match host::set_styled_decorations(path, SET, &items) {
            Ok(()) => {
                self.pushed.insert(path.to_owned(), key);
            }
            Err(e) => host::log(
                openidea_plugin::LogLevel::Warn,
                &format!("rainbow-code: could not decorate {path}: {e}"),
            ),
        }
    }

    fn clear(&mut self, path: &str) {
        if self.pushed.remove(path).is_some() {
            let _ = host::set_styled_decorations(path, SET, &[]);
        }
    }

    /// Clear unconditionally: used when the host may still hold a set this
    /// instance has no record of (after idle reclaim).
    fn clear_now(&mut self, path: &str) {
        self.pushed.remove(path);
        let _ = host::set_styled_decorations(path, SET, &[]);
    }

    fn subscribe_all() {
        // Subscriptions survive idle reclaim; re-subscribing on every
        // activation is harmless and covers fresh installs mid-session.
        let _ = host::subscribe(EventKind::FileOpened);
        let _ = host::subscribe(EventKind::EditorFocused);
        let _ = host::subscribe(EventKind::FileClosed);
        let _ = host::subscribe(EventKind::SettingsChanged);
        let options = SubscriptionOptions::new(["**"]).with_debounce_ms(DEBOUNCE_MS);
        let _ = host::subscribe_paths_with_options(EventKind::DocumentChanged.name(), &options);
    }
}

impl Plugin for Main {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        Self::subscribe_all();
        self.sync_all();
        Ok(())
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        let mut sync_all = false;
        for event in events {
            match event {
                Event::DocumentChanged(change) => match &change.project {
                    // The event's path is project-relative: rebuild absolute.
                    Some(root) => {
                        let path = format!("{}/{}", root.trim_end_matches('/'), change.path);
                        self.sync_path(&path);
                    }
                    // The workbench posts edits without a project, with an
                    // absolute path; fall back to a full sync otherwise.
                    None if is_absolute(&change.path) => self.sync_path(&change.path),
                    None => sync_all = true,
                },
                Event::FileOpened(path) => self.sync_path(path),
                Event::EditorFocused(Some(path)) => self.sync_path(path),
                Event::EditorFocused(None) => sync_all = true,
                Event::Other { kind, data } if kind == "file-closed" => {
                    // data is the JSON-encoded absolute path. Clear even when
                    // this instance never pushed (it may have been reclaimed
                    // while the host kept the set).
                    if let Ok(path) = serde_json::from_str::<String>(data) {
                        self.clear_now(&path);
                    }
                }
                // The workbench also sends this after a plugin subscribes,
                // which is what brings a freshly installed or reloaded
                // instance a window-bound chance to push open editors.
                Event::Other { kind, .. } if kind == "settings-changed" => sync_all = true,
                _ => {}
            }
        }
        if sync_all {
            self.sync_all();
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    const CAPS: &[&str] = &["editor.read", "project.read", "events"];

    fn installed() -> MockHost {
        MockHost::install().with_capabilities(CAPS)
    }

    /// The items of the single pushed decoration set (empty when none).
    fn first_set(host: &MockHost) -> Vec<StyledDecoration> {
        host.styled_decorations().values().next().cloned().unwrap_or_default()
    }

    #[test]
    fn activate_decorates_already_open_editors() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        let items = first_set(&host);
        // `let` is a keyword: userName + userAge, two items.
        assert_eq!(items.len(), 2);
        let color = |i: usize| items[i].colors.as_ref().unwrap().foreground.clone();
        assert!(color(0).as_deref().is_some_and(|c| c.starts_with('#')));
        // Same prefix group (`user`) → same color.
        assert_eq!(color(0), color(1));
    }

    #[test]
    fn activate_skips_unsupported_languages() {
        let host = installed();
        host.open_editor("/project/notes.md", "markdown", "# hello world\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        assert!(first_set(&host).is_empty());
    }

    #[test]
    fn settings_changed_recolors_with_the_light_palette() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        let dark_color = first_set(&host)[0].colors.as_ref().unwrap().foreground.clone();

        host.set_setting("palette", "\"light\"");
        plugin.handle_events(
            &[Event::Other { kind: "settings-changed".into(), data: "[\"palette\"]".into() }],
            &host.invocation(),
        );
        let light_color = first_set(&host)[0].colors.as_ref().unwrap().foreground.clone();
        assert_ne!(dark_color, light_color, "palette switch recolors");
        assert!(
            palette::LIGHT.iter().any(|c| c.eq_ignore_ascii_case(light_color.as_deref().unwrap())),
            "light palette color, got {light_color:?}"
        );
    }

    #[test]
    fn disabled_clears_pushed_decorations() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        assert_eq!(first_set(&host).len(), 2);

        host.set_setting("enabled", "false");
        plugin.handle_events(
            &[Event::Other { kind: "settings-changed".into(), data: "[\"enabled\"]".into() }],
            &host.invocation(),
        );
        assert!(
            host.styled_decorations().values().all(|v| v.is_empty()),
            "disabling clears every pushed set"
        );
    }

    #[test]
    fn document_changed_repushes_the_file() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        assert_eq!(first_set(&host).len(), 2);

        // Simulate an edit adding another identifier occurrence.
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge + userCount;\n", &[]);
        plugin.handle_events(
            &[Event::DocumentChanged(openidea_plugin::DocumentChanged {
                path: "src/main.rs".into(),
                project: Some("/project".into()),
                base_version: 1,
                version: 2,
                changes: Vec::new(),
            })],
            &host.invocation(),
        );
        assert_eq!(first_set(&host).len(), 3);
    }

    #[test]
    fn workbench_document_changed_uses_an_absolute_path() {
        // The workbench posts edits with `project: null` and an absolute
        // path; that file alone is re-pushed.
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        assert_eq!(first_set(&host).len(), 2);

        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge + userCount;\n", &[]);
        plugin.handle_events(
            &[Event::DocumentChanged(openidea_plugin::DocumentChanged {
                path: "/project/src/main.rs".into(),
                project: None,
                base_version: 1,
                version: 2,
                changes: Vec::new(),
            })],
            &host.invocation(),
        );
        assert_eq!(first_set(&host).len(), 3);
    }

    #[test]
    fn editor_focused_syncs_that_file() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        plugin.handle_events(
            &[Event::EditorFocused(Some("/project/src/main.rs".into()))],
            &host.invocation(),
        );
        assert_eq!(first_set(&host).len(), 2);
    }

    #[test]
    fn file_closed_clears_its_decorations() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let userName = userAge;\n", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        assert_eq!(first_set(&host).len(), 2);

        plugin.handle_events(
            &[Event::Other { kind: "file-closed".into(), data: "\"/project/src/main.rs\"".into() }],
            &host.invocation(),
        );
        assert!(
            host.styled_decorations().values().all(|v| v.is_empty()),
            "closed file's set is cleared"
        );
    }

    #[test]
    fn counts_identifiers_in_the_active_file() {
        let host = installed();
        host.open_editor("/project/src/main.rs", "rust", "let total = total + 1;\n", &[]);
        let mut plugin = Main::default();
        let out = plugin.run_command("identifier-count", &host.invocation(), None).unwrap();
        // `let` is a keyword; `total` appears twice.
        assert_eq!(out.as_deref(), Some("2 identifiers in /project/src/main.rs"));
    }

    #[test]
    fn config_parsing_and_clamps() {
        let cfg = Config::from_values(None, None, None, None);
        assert!((cfg.enabled, cfg.colors, cfg.min_word, cfg.palette) == (true, 6, 2, palette::Mode::Dark));
        let cfg = Config::from_values(Some(false), Some(99), Some(0), Some("light"));
        assert!(
            (cfg.enabled, cfg.colors, cfg.min_word, cfg.palette)
                == (false, palette::SLOTS, 1, palette::Mode::Light)
        );
    }

    #[test]
    fn decorations_use_utf16_ranges() {
        let host = installed();
        // The emoji is two UTF-16 units; `beta` must start at column 10, not 9.
        host.open_editor("/project/src/main.rs", "rust", "alpha \"🎉\" beta", &[]);
        let mut plugin = Main::default();
        plugin.activate(&host.context("test")).unwrap();
        let items = first_set(&host);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].range.start.character, 11);
    }
}
