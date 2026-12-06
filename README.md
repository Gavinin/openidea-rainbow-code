# openidea-rainbow-code

<p align="center">
  <img src="assets/logo.png" alt="Rainbow Code logo — rainbow-colored code text" width="560">
</p>

**Rainbow Code** is an OpenIDEA plugin that colors identifiers per file:
identifiers sharing a prefix or suffix (`userName`/`userAge`,
`fooCount`/`barCount`) get the same color, and different groups get different
colors. Every other identifier gets its own stable color, so related names are
easy to trace through a file.

## How it works

- A semantic-tokens provider (`src/lib.rs`) scans the open document
  (`src/scan.rs`), skipping comments, strings, numbers and keywords per
  language (`src/lang.rs`; 24 languages including Java/Kotlin/Scala/F#, C/C++/
  C#/GDScript, JS/TS, HTML/XML/Vue/Jinja, PHP, Python/Dart/Rust/Go, YAML).
- Identifiers are split into words and grouped by shared first/last word;
  each group hashes (FNV-1a) to one of eight palette slots, so colors are
  deterministic and never reshuffle when you edit (`src/group.rs`).
- OpenIDEA semantic tokens carry no colors, so slots map onto theme token
  kinds (`src/palette.rs`). On the stock themes 3–4 slots are visibly
  distinct; the bundled **Rainbow Code Dark** / **Rainbow Code Light** themes
  (`themes/`) give all eight slots curated colors with ≥ 4.5:1 WCAG contrast.
  Select one under Settings › Appearance for the full effect.

Settings (Settings › Rainbow Code): enable/disable, number of colors (2–8,
default 6), minimum shared-word length (default 2).

Note: the IDE asks a semantic-tokens provider for a document's tokens only
when the document opens or changes. Files already open when the plugin is
installed or reloaded are colored after their next edit; newly opened files
are colored immediately.

## Development

```sh
cargo test                       # logic, against the SDK's mock host
openidea-plugin build            # → dist/plugin.wasm, validated like an install
openidea-plugin link             # load this folder in the IDE (Settings › Plugins)
```

Edit loop: edit → `openidea-plugin build` → Find Action › **Reload Plugins**.
The command **Rainbow Code: Identifier Count** reports the scan for the
active file. See `AGENTS.md` for platform constraints and architecture notes.

## License

Apache License 2.0 — see [LICENSE](LICENSE). You may use, modify, and
distribute this plugin, including commercially. Planned
subscription/premium features will be distributed under separate terms.
