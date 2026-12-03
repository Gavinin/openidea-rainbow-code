//! Per-language lexer specs: what to skip (comments, strings), what to
//! ignore (keywords), and how to scan (code, markup, YAML keys).
//!
//! The scanner stays language-agnostic; everything it needs is data here.
//! Language ids match OpenIDEA's registry (`languages/*.toml` in the IDE
//! source); [`LANGUAGES`] mirrors the provider list in `plugin.toml`.

/// How documents of a language are scanned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Plain source code.
    Code,
    /// YAML: only mapping keys are identifiers; values are data.
    YamlKeys,
    /// HTML/XML/Vue/Jinja: prose is skipped; tags, attributes and embedded
    /// code regions hold the identifiers.
    Markup(MarkupSpec),
}

/// Which markup constructs a language uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MarkupSpec {
    /// `<tag attr="…">` regions; prose between tags is skipped.
    pub html_tags: bool,
    /// `<script>…</script>` content is scanned as code.
    pub script: bool,
    /// `{{ expr }}` regions are scanned as code (Vue, Jinja).
    pub mustache: bool,
    /// `{% stmt %}` regions and `{# comment #}` (Jinja).
    pub jinja: bool,
    /// `<?php … ?>` / `<?= … ?>` / `<? … ?>` regions are scanned as code
    /// (PHP); everything outside them is prose (PHP files mix with HTML).
    pub php: bool,
}

/// One string form, e.g. `"…"` or a Python `'''…'''` triple.
pub struct StrSpec {
    pub open: &'static str,
    pub close: &'static str,
    /// Backslash escapes the next character inside.
    pub escape: bool,
    /// Rust-style `'a'` char literal vs `'a` lifetime: only treat the quote
    /// as a string opener when it looks like a char literal.
    pub char_literal: bool,
}

/// Everything the scanner needs to know about one language.
pub struct LangSpec {
    pub mode: Mode,
    pub line_comments: &'static [&'static str],
    pub block_comments: &'static [(&'static str, &'static str)],
    /// Longest `open` first, so `"""` wins over `"`.
    pub strings: &'static [StrSpec],
    /// Alphabetical order, for binary search.
    pub keywords: &'static [&'static str],
    /// Rust-style nested `/* /* */ */` block comments.
    pub nested_block_comments: bool,
    /// Identifier-shaped string prefixes (`f"…"`, `r"…"`; case-insensitive),
    /// so the prefix letter is not colored as a name.
    pub string_prefixes: &'static [&'static str],
}

const DQ: StrSpec = StrSpec { open: "\"", close: "\"", escape: true, char_literal: false };
const SQ: StrSpec = StrSpec { open: "'", close: "'", escape: true, char_literal: false };
/// Rust `'…'`: char literal, never a lifetime opener.
const SQ_CHAR: StrSpec = StrSpec { open: "'", close: "'", escape: true, char_literal: true };
const BT: StrSpec = StrSpec { open: "`", close: "`", escape: true, char_literal: false };
const BT_RAW: StrSpec = StrSpec { open: "`", close: "`", escape: false, char_literal: false };
const TRIPLE_DQ: StrSpec = StrSpec { open: "\"\"\"", close: "\"\"\"", escape: true, char_literal: false };
/// Kotlin `"""…"""` raw string: no escapes.
const TRIPLE_DQ_RAW: StrSpec = StrSpec { open: "\"\"\"", close: "\"\"\"", escape: false, char_literal: false };
const TRIPLE_SQ: StrSpec = StrSpec { open: "'''", close: "'''", escape: true, char_literal: false };

const LINE_CPP: &[&str] = &["//"];
const LINE_HASH: &[&str] = &["#"];
const BLOCK_CPP: &[(&str, &str)] = &[("/*", "*/")];
const BLOCK_ML: &[(&str, &str)] = &[("(*", "*)")];
const BLOCK_HTML: &[(&str, &str)] = &[("<!--", "-->")];
const BLOCK_JINJA: &[(&str, &str)] = &[("{#", "#}")];

const NO_KEYWORDS: &[&str] = &[];

const KW_JAVA: &[&str] = &[
    "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue",
    "default", "do", "double", "else", "enum", "extends", "false", "final", "finally", "float", "for", "goto", "if",
    "implements", "import", "instanceof", "int", "interface", "long", "native", "new", "null", "package", "permits",
    "private", "protected", "public", "record", "return", "sealed", "short", "static", "strictfp", "super", "switch",
    "synchronized", "this", "throw", "throws", "transient", "true", "try", "var", "void", "volatile", "while", "yield",
];

const KW_KOTLIN: &[&str] = &[
    "annotation", "as", "break", "by", "class", "companion", "const", "constructor", "continue", "data", "delegate",
    "do", "else", "enum", "external", "false", "final", "for", "fun", "get", "if", "import", "in", "init", "inline",
    "inner", "interface", "internal", "is", "lateinit", "lazy", "null", "object", "open", "operator", "out", "override",
    "package", "private", "protected", "public", "reified", "return", "sealed", "set", "super", "suspend", "tailrec",
    "this", "throw", "true", "try", "typealias", "typeof", "val", "value", "var", "vararg", "when", "while",
];

const KW_SCALA: &[&str] = &[
    "abstract", "case", "catch", "class", "def", "derives", "do", "else", "end", "enum", "export", "extends",
    "extension", "false", "final", "finally", "for", "forSome", "given", "if", "implicit", "import", "infix", "inline",
    "lazy", "match", "new", "null", "object", "opaque", "open", "override", "package", "private", "protected", "return",
    "sealed", "super", "then", "this", "throw", "trait", "transparent", "true", "try", "type", "using", "val", "var",
    "while", "with", "yield",
];

const KW_FSHARP: &[&str] = &[
    "abstract", "and", "as", "assert", "base", "begin", "class", "default", "delegate", "do", "done", "downcast",
    "downto", "elif", "else", "end", "exception", "extern", "false", "finally", "fixed", "for", "fun", "function",
    "global", "if", "in", "inherit", "inline", "interface", "internal", "lazy", "let", "match", "member", "module",
    "mutable", "namespace", "new", "null", "of", "open", "or", "override", "private", "public", "rec", "return", "sig",
    "static", "struct", "then", "to", "true", "try", "type", "upcast", "use", "val", "void", "when", "while", "with",
    "yield",
];

const KW_C: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float",
    "for", "goto", "if", "inline", "int", "long", "register", "restrict", "return", "short", "signed", "sizeof",
    "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while",
];

const KW_CPP: &[&str] = &[
    "alignas", "alignof", "and", "and_eq", "asm", "auto", "bitand", "bitor", "bool", "break", "case", "catch", "char",
    "char16_t", "char32_t", "char8_t", "class", "co_await", "co_return", "co_yield", "compl", "concept", "const",
    "const_cast", "consteval", "constexpr", "constinit", "continue", "decltype", "default", "delete", "do", "double",
    "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "float", "for", "friend", "goto", "if",
    "inline", "int", "long", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator", "or",
    "or_eq", "private", "protected", "public", "register", "reinterpret_cast", "requires", "restrict", "return",
    "short", "signed", "sizeof", "static", "static_assert", "static_cast", "struct", "switch", "template", "this",
    "thread_local", "throw", "true", "try", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual",
    "void", "volatile", "wchar_t", "while", "xor", "xor_eq",
];

const KW_CSHARP: &[&str] = &[
    "abstract", "as", "base", "bool", "break", "byte", "case", "catch", "char", "checked", "class", "const",
    "continue", "decimal", "default", "delegate", "do", "double", "else", "enum", "event", "explicit", "extern",
    "false", "finally", "fixed", "float", "for", "foreach", "goto", "if", "implicit", "in", "int", "interface",
    "internal", "is", "lock", "long", "namespace", "new", "null", "object", "operator", "out", "override", "params",
    "private", "protected", "public", "readonly", "record", "ref", "return", "sbyte", "sealed", "short", "sizeof",
    "stackalloc", "static", "string", "struct", "switch", "this", "throw", "true", "try", "typeof", "uint", "ulong",
    "unchecked", "unsafe", "ushort", "using", "var", "virtual", "void", "while",
];

const KW_GDSCRIPT: &[&str] = &[
    "and", "as", "await", "break", "class", "class_name", "const", "continue", "elif", "else", "enum", "export",
    "extends", "false", "for", "func", "if", "in", "is", "match", "not", "null", "onready", "or", "pass", "preload",
    "return", "self", "signal", "static", "super", "true", "var", "void", "while", "yield",
];

/// GDScript's shading language is GLSL-like; built-in vector/matrix/sampler
/// types count as keywords so only user names are colored.
const KW_GDSHADER: &[&str] = &[
    "attribute", "bool", "break", "bvec2", "bvec3", "bvec4", "case", "centroid", "coherent", "const", "continue",
    "default", "discard", "do", "double", "else", "false", "flat", "float", "for", "highp", "if", "in", "inout",
    "int", "invariant", "ivec2", "ivec3", "ivec4", "lowp", "mat2", "mat3", "mat4", "mediump", "noperspective", "out",
    "precision", "readonly", "restrict", "return", "sampler1D", "sampler2D", "sampler3D", "samplerCube", "struct",
    "switch", "true", "uint", "uniform", "uvec2", "uvec3", "uvec4", "varying", "vec2", "vec3", "vec4", "void",
    "volatile", "while", "writeonly",
];

const KW_JS: &[&str] = &[
    "abstract", "any", "as", "async", "await", "boolean", "break", "case", "catch", "class", "const", "continue",
    "debugger", "declare", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for",
    "from", "function", "get", "if", "implements", "import", "in", "infer", "instanceof", "interface", "is", "keyof",
    "let", "namespace", "never", "new", "null", "number", "object", "of", "package", "private", "protected", "public",
    "readonly", "return", "satisfies", "set", "static", "string", "super", "switch", "symbol", "this", "throw", "true",
    "try", "type", "typeof", "undefined", "unknown", "var", "void", "while", "with", "yield",
];

const KW_PYTHON: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def",
    "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "match", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

const KW_DART: &[&str] = &[
    "abstract", "as", "assert", "async", "await", "base", "break", "case", "catch", "class", "const", "continue",
    "covariant", "default", "deferred", "do", "dynamic", "else", "enum", "export", "extends", "extension", "external",
    "factory", "false", "final", "finally", "for", "get", "hide", "if", "implements", "import", "in", "interface",
    "is", "late", "library", "mixin", "new", "null", "on", "operator", "out", "part", "required", "rethrow", "return",
    "sealed", "set", "show", "static", "super", "switch", "sync", "this", "throw", "true", "try", "type", "typedef",
    "var", "void", "when", "while", "with", "yield",
];

const KW_RUST: &[&str] = &[
    "Self", "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
];

const KW_GO: &[&str] = &[
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "false", "for", "func",
    "go", "goto", "if", "import", "interface", "iota", "map", "nil", "package", "range", "return", "select", "struct",
    "switch", "true", "type", "var",
];

/// Jinja2 statement keywords and expression literals.
const KW_JINJA: &[&str] = &[
    "and", "async", "autoescape", "await", "block", "call", "context", "do", "elif", "else", "endautoescape",
    "endblock", "endcall", "endfilter", "endif", "endmacro", "endraw", "endtrans", "endwith", "extends", "false",
    "filter", "for", "from", "if", "ignore", "import", "in", "include", "is", "macro", "missing", "none", "not", "or",
    "pluralize", "raw", "recursive", "required", "scoped", "set", "trans", "true", "with", "without",
];

/// PHP keywords (variables keep their `$` sigil in the scanned name; the
/// grouping word-splitter drops it, so `$foo` groups as `foo`). Heredoc /
/// nowdoc (`<<<EOT`) is not a string form here — its body scans as code.
const KW_PHP: &[&str] = &[
    "abstract", "and", "array", "as", "break", "callable", "case", "catch", "class", "clone", "const", "continue",
    "declare", "default", "do", "echo", "else", "elseif", "empty", "enddeclare", "endfor", "endforeach", "endif",
    "endswitch", "endwhile", "enum", "eval", "exit", "extends", "false", "final", "finally", "fn", "for", "foreach",
    "function", "global", "goto", "if", "implements", "include", "include_once", "instanceof", "insteadof",
    "interface", "isset", "list", "match", "namespace", "new", "null", "or", "print", "private", "protected",
    "public", "readonly", "require", "require_once", "return", "static", "switch", "throw", "trait", "true", "try",
    "unset", "use", "var", "void", "while", "xor", "yield",
];

macro_rules! spec {
    ($mode:expr, $line:expr, $block:expr, $strings:expr, $keywords:expr) => {
        LangSpec {
            mode: $mode,
            line_comments: $line,
            block_comments: $block,
            strings: $strings,
            keywords: $keywords,
            nested_block_comments: false,
            string_prefixes: &[],
        }
    };
}

const MARKUP_HTML: MarkupSpec = MarkupSpec { html_tags: true, script: true, mustache: false, jinja: false, php: false };
const MARKUP_XML: MarkupSpec = MarkupSpec { html_tags: true, script: false, mustache: false, jinja: false, php: false };
const MARKUP_VUE: MarkupSpec = MarkupSpec { html_tags: true, script: true, mustache: true, jinja: false, php: false };
const MARKUP_JINJA_HTML: MarkupSpec =
    MarkupSpec { html_tags: true, script: true, mustache: true, jinja: true, php: false };
const MARKUP_JINJA: MarkupSpec =
    MarkupSpec { html_tags: false, script: false, mustache: true, jinja: true, php: false };
const MARKUP_PHP: MarkupSpec =
    MarkupSpec { html_tags: false, script: false, mustache: false, jinja: false, php: true };

static JAVA: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[TRIPLE_DQ, DQ, SQ], KW_JAVA);
static KOTLIN: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[TRIPLE_DQ_RAW, DQ, SQ], KW_KOTLIN);
// Scala string interpolators: `s"…"`, `f"…"`, `raw"…"`.
static SCALA: LangSpec = LangSpec {
    mode: Mode::Code,
    line_comments: LINE_CPP,
    block_comments: BLOCK_CPP,
    strings: &[TRIPLE_DQ, DQ, SQ],
    keywords: KW_SCALA,
    nested_block_comments: false,
    string_prefixes: &["f", "raw", "s"],
};
static FSHARP: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_ML, &[TRIPLE_DQ, DQ, SQ], KW_FSHARP);
static C: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[DQ, SQ], KW_C);
static CPP: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[DQ, SQ], KW_CPP);
static CSHARP: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[DQ, SQ], KW_CSHARP);
static GDSCRIPT: LangSpec = spec!(Mode::Code, LINE_HASH, &[], &[TRIPLE_DQ, DQ, SQ], KW_GDSCRIPT);
static GDSHADER: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[DQ], KW_GDSHADER);
static JS: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[BT, DQ, SQ], KW_JS);
// Python string prefixes: r/b/u/f and their two-letter combinations.
static PYTHON: LangSpec = LangSpec {
    mode: Mode::Code,
    line_comments: LINE_HASH,
    block_comments: &[],
    strings: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ],
    keywords: KW_PYTHON,
    nested_block_comments: false,
    string_prefixes: &["b", "br", "f", "fr", "r", "rb", "u"],
};
// Dart raw strings: `r"…"`.
static DART: LangSpec = LangSpec {
    mode: Mode::Code,
    line_comments: LINE_CPP,
    block_comments: BLOCK_CPP,
    strings: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ],
    keywords: KW_DART,
    nested_block_comments: false,
    string_prefixes: &["r"],
};
// Rust block comments nest; `'` obeys the char-literal heuristic (SQ_CHAR);
// raw strings are `r"…"` / `r#"…"#`.
static RUST: LangSpec = LangSpec {
    mode: Mode::Code,
    line_comments: LINE_CPP,
    block_comments: BLOCK_CPP,
    strings: &[DQ, SQ_CHAR],
    keywords: KW_RUST,
    nested_block_comments: true,
    string_prefixes: &["r"],
};
static GO: LangSpec = spec!(Mode::Code, LINE_CPP, BLOCK_CPP, &[DQ, SQ, BT_RAW], KW_GO);
static HTML: LangSpec = spec!(Mode::Markup(MARKUP_HTML), &[], BLOCK_HTML, &[DQ, SQ], NO_KEYWORDS);
static XML: LangSpec = spec!(Mode::Markup(MARKUP_XML), &[], BLOCK_HTML, &[DQ, SQ], NO_KEYWORDS);
static VUE: LangSpec = spec!(Mode::Markup(MARKUP_VUE), LINE_CPP, &[("<!--", "-->"), ("/*", "*/")], &[BT, DQ, SQ], KW_JS);
static JINJA_HTML: LangSpec = spec!(
    Mode::Markup(MARKUP_JINJA_HTML),
    &[],
    &[("<!--", "-->"), ("{#", "#}")],
    &[DQ, SQ],
    KW_JINJA
);
static JINJA: LangSpec = spec!(Mode::Markup(MARKUP_JINJA), &[], BLOCK_JINJA, &[DQ, SQ], KW_JINJA);
// PHP files interleave HTML: only `<?…?>` regions are code.
static PHP: LangSpec = spec!(Mode::Markup(MARKUP_PHP), &["//", "#"], BLOCK_CPP, &[DQ, SQ], KW_PHP);
static YAML: LangSpec = spec!(Mode::YamlKeys, LINE_HASH, &[], &[DQ, SQ], NO_KEYWORDS);

/// The languages this plugin colors, mirroring `plugin.toml`'s provider list.
/// Every id is a built-in OpenIDEA language; anything else gets no tokens.
/// Referenced by the tests that keep the manifest and this table in sync.
#[cfg(test)]
pub const LANGUAGES: &[&str] = &[
    "java", "kotlin", "scala", "fsharp", "c", "cpp", "csharp", "gdscript", "gdshader", "javascript",
    "javascriptreact", "typescript", "typescriptreact", "html", "xml", "vue", "jinja", "jinja-html", "php", "python",
    "dart", "rust", "go", "yaml",
];

/// The spec for an OpenIDEA language id, `None` for unsupported languages.
pub fn spec(language: &str) -> Option<&'static LangSpec> {
    Some(match language {
        "java" => &JAVA,
        "kotlin" => &KOTLIN,
        "scala" => &SCALA,
        "fsharp" => &FSHARP,
        "c" => &C,
        "cpp" => &CPP,
        "csharp" => &CSHARP,
        "gdscript" => &GDSCRIPT,
        "gdshader" => &GDSHADER,
        "javascript" | "javascriptreact" | "typescript" | "typescriptreact" => &JS,
        "python" => &PYTHON,
        "dart" => &DART,
        "rust" => &RUST,
        "go" => &GO,
        "html" => &HTML,
        "xml" => &XML,
        "vue" => &VUE,
        "jinja" => &JINJA,
        "jinja-html" => &JINJA_HTML,
        "php" => &PHP,
        "yaml" => &YAML,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_declared_language_has_a_spec() {
        for id in LANGUAGES {
            assert!(spec(id).is_some(), "no spec for {id}");
        }
    }

    #[test]
    fn unsupported_languages_have_no_spec() {
        for id in ["plaintext", "markdown", "sql", "pug", "hlsl", "cshtml", ""] {
            assert!(spec(id).is_none(), "unexpected spec for {id}");
        }
    }

    #[test]
    fn keyword_lists_are_sorted_for_binary_search() {
        for id in LANGUAGES {
            let kw = spec(id).unwrap().keywords;
            assert!(kw.windows(2).all(|w| w[0] < w[1]), "keywords of {id} are not sorted");
        }
    }

    #[test]
    fn string_specs_are_longest_open_first() {
        for id in LANGUAGES {
            let strings = spec(id).unwrap().strings;
            assert!(
                strings.windows(2).all(|w| w[0].open.len() >= w[1].open.len()),
                "strings of {id} are not longest-open-first"
            );
        }
    }
}
