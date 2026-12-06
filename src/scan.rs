//! Spec-driven identifier scan: one pass, no regex, no backtracking.
//!
//! Driven entirely by [`LangSpec`](crate::lang::LangSpec): comments, strings
//! and keywords are skipped; everything language-specific is data in
//! `lang.rs`. Returned ranges are UTF-8 byte offsets; `text::position` turns
//! them into editor coordinates (0-based lines, UTF-16 columns).

use crate::lang::{LangSpec, MarkupSpec, Mode};
use std::ops::Range;

/// All identifier spans in `text`, in document order, per the language spec.
pub fn identifiers(text: &str, spec: &LangSpec) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    match spec.mode {
        Mode::Code => {
            scan_code(text, 0, text.len(), spec, None, &mut out);
        }
        Mode::YamlKeys => scan_yaml_keys(text, &mut out),
        Mode::Markup(markup) => scan_markup(text, spec, markup, &mut out),
    }
    out
}

/// Where a code region ends: `{{…}}`/`{%…%}` close exactly, `</script`
/// matches ASCII case-insensitively.
#[derive(Clone, Copy)]
enum RegionEnd {
    Exact(&'static str),
    AsciiCi(&'static str),
}

impl RegionEnd {
    fn matches(self, text: &str, i: usize, end: usize) -> bool {
        match self {
            RegionEnd::Exact(pat) => at(text, i, end, pat),
            RegionEnd::AsciiCi(pat) => at_ci(text, i, end, pat),
        }
    }
}

/// `pat` (ASCII) occurs at byte offset `i`, inside the `end` bound.
fn at(text: &str, i: usize, end: usize, pat: &str) -> bool {
    i + pat.len() <= end && text.get(i..i + pat.len()) == Some(pat)
}

/// Same, ASCII case-insensitively. `get` keeps a pattern end that lands
/// inside a multi-byte character from panicking the slice.
fn at_ci(text: &str, i: usize, end: usize, pat: &str) -> bool {
    i + pat.len() <= end && text.get(i..i + pat.len()).map_or(false, |s| s.eq_ignore_ascii_case(pat))
}

fn char_at(text: &str, i: usize, end: usize) -> Option<char> {
    if i >= end { None } else { text[i..].chars().next() }
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphabetic()
}

fn is_ident_continue(c: char) -> bool {
    is_ident_start(c) || c.is_numeric()
}

fn is_keyword(spec: &LangSpec, name: &str) -> bool {
    spec.keywords.binary_search(&name).is_ok()
}

/// An identifier immediately before a quote that is really a string prefix
/// (Python `f"…"`, Rust `r"…"`, C# `$"…"`): don't color the prefix.
fn is_string_prefix(spec: &LangSpec, text: &str, i: usize, end: usize, name: &str) -> bool {
    match char_at(text, i, end) {
        Some('"') | Some('\'') => {
            name == "$" || spec.string_prefixes.iter().any(|p| name.eq_ignore_ascii_case(p))
        }
        _ => false,
    }
}

/// Skip a line comment starting at `i` (just past its prefix); returns the
/// offset after the newline, or `end`.
fn skip_line_comment(text: &str, i: usize, end: usize) -> usize {
    match text[i..end].find('\n') {
        Some(nl) => i + nl + 1,
        None => end,
    }
}

/// Skip a block comment starting at `i` (just past its opener).
fn skip_block_comment(text: &str, mut i: usize, end: usize, open: &str, close: &str, nested: bool) -> usize {
    let mut depth = 1u32;
    while i < end {
        if at(text, i, end, close) {
            depth -= 1;
            i += close.len();
            if depth == 0 {
                return i;
            }
            continue;
        }
        if nested && at(text, i, end, open) {
            depth += 1;
            i += open.len();
            continue;
        }
        i += char_at(text, i, end).map_or(1, |c| c.len_utf8());
    }
    end
}

/// Does string `s` open at `i`? With `char_literal` (Rust), `'a` is a
/// lifetime, not a string: only `'a'`, `''` and `'\…` count.
fn string_opens(text: &str, i: usize, end: usize, s: &crate::lang::StrSpec) -> bool {
    if !at(text, i, end, s.open) {
        return false;
    }
    if !s.char_literal {
        return true;
    }
    let after = i + s.open.len();
    let Some(c1) = char_at(text, after, end) else { return false };
    if c1 == '\\' {
        return true;
    }
    char_at(text, after + c1.len_utf8(), end) == Some('\'')
}

/// Skip a string whose opener was matched at `i`; returns past the closer
/// (or `end` for an unterminated string).
fn skip_string(text: &str, i: usize, end: usize, s: &crate::lang::StrSpec) -> usize {
    let mut i = i + s.open.len();
    while i < end {
        if at(text, i, end, s.close) {
            return i + s.close.len();
        }
        let c = char_at(text, i, end).unwrap_or('\0');
        if s.escape && c == '\\' {
            i += 1;
            if let Some(escaped) = char_at(text, i, end) {
                i += escaped.len_utf8();
            }
        } else {
            i += c.len_utf8().max(1);
        }
    }
    end
}

/// Scan source code in `[i, end)`; stops at the region terminator when one
/// is set and returns the terminator's offset (or `end`).
fn scan_code(
    text: &str,
    mut i: usize,
    end: usize,
    spec: &LangSpec,
    terminator: Option<RegionEnd>,
    out: &mut Vec<Range<usize>>,
) -> usize {
    while i < end {
        if let Some(region_end) = terminator {
            if region_end.matches(text, i, end) {
                return i;
            }
        }
        if let Some(prefix) = spec.line_comments.iter().find(|p| at(text, i, end, p)) {
            i = skip_line_comment(text, i + prefix.len(), end);
            continue;
        }
        if let Some((open, close)) = spec.block_comments.iter().find(|(open, _)| at(text, i, end, open)) {
            i = skip_block_comment(text, i + open.len(), end, open, close, spec.nested_block_comments);
            continue;
        }
        // Specs list longest opener first, so `"""` matches before `"`.
        if let Some(s) = spec.strings.iter().find(|s| string_opens(text, i, end, s)) {
            i = skip_string(text, i, end, s);
            continue;
        }
        let Some(c) = char_at(text, i, end) else { break };
        if is_ident_start(c) {
            let start = i;
            i += c.len_utf8();
            while let Some(c) = char_at(text, i, end) {
                if !is_ident_continue(c) {
                    break;
                }
                i += c.len_utf8();
            }
            let name = &text[start..i];
            if is_string_prefix(spec, text, i, end, name) {
                continue;
            }
            // `0xFF`, `1e5`: a letter run right after a digit is the tail of
            // a number, not an identifier.
            let after_digit = start > 0 && text.as_bytes()[start - 1].is_ascii_digit();
            if after_digit || is_keyword(spec, name) {
                continue;
            }
            out.push(start..i);
        } else {
            i += c.len_utf8();
        }
    }
    i
}

/// Scan one `<tag …>` region: the tag name and attribute names are
/// identifiers; attribute values are strings. Returns after the closing
/// `>`; a `<script>` tag hands its content to the code scanner.
fn scan_tag(
    text: &str,
    mut i: usize,
    end: usize,
    spec: &LangSpec,
    markup: MarkupSpec,
    out: &mut Vec<Range<usize>>,
) -> usize {
    if at(text, i, end, "/") {
        i += 1;
    }
    // Tag names and attribute names (custom elements, `data-*`) may contain
    // `-`; they are colored without keyword filtering — `class="…"` is an
    // attribute, not JS's `class`.
    let name_start = i;
    while let Some(c) = char_at(text, i, end) {
        if !is_ident_continue(c) && c != '-' {
            break;
        }
        i += c.len_utf8();
    }
    let name_end = i;
    if name_start < name_end {
        out.push(name_start..name_end);
    }
    let is_script = markup.script && text[name_start..name_end].eq_ignore_ascii_case("script");

    while i < end {
        if let Some(s) = spec.strings.iter().find(|s| string_opens(text, i, end, s)) {
            i = skip_string(text, i, end, s);
            continue;
        }
        if at(text, i, end, "/>") {
            return i + 2;
        }
        let c = char_at(text, i, end).unwrap_or('\0');
        if c == '>' {
            i += 1;
            if is_script {
                i = scan_code(text, i, end, spec, Some(RegionEnd::AsciiCi("</script")), out);
            }
            return i;
        }
        if is_ident_start(c) {
            let start = i;
            i += c.len_utf8();
            while let Some(c) = char_at(text, i, end) {
                if !is_ident_continue(c) && c != '-' {
                    break;
                }
                i += c.len_utf8();
            }
            out.push(start..i);
        } else {
            i += c.len_utf8().max(1);
        }
    }
    i
}

/// Markup scan: prose is skipped; tags/attributes and `{{…}}`, `{%…%}` and
/// `<script>` code regions are scanned.
fn scan_markup(text: &str, spec: &LangSpec, markup: MarkupSpec, out: &mut Vec<Range<usize>>) {
    let end = text.len();
    let mut i = 0;
    while i < end {
        if markup.jinja && at(text, i, end, "{#") {
            i = skip_block_comment(text, i + 2, end, "{#", "#}", false);
            continue;
        }
        if markup.html_tags && at(text, i, end, "<!--") {
            i = skip_block_comment(text, i + 4, end, "<!--", "-->", false);
            continue;
        }
        if markup.mustache && at(text, i, end, "{{") {
            i = scan_code(text, i + 2, end, spec, Some(RegionEnd::Exact("}}")), out);
            if at(text, i, end, "}}") {
                i += 2;
            }
            continue;
        }
        if markup.jinja && at(text, i, end, "{%") {
            i = scan_code(text, i + 2, end, spec, Some(RegionEnd::Exact("%}")), out);
            if at(text, i, end, "%}") {
                i += 2;
            }
            continue;
        }
        if markup.php && at(text, i, end, "<?") {
            // Code regions: `<?php … ?>`, `<?= … ?>`, short `<? … ?>`.
            // `<?xml` in prose (templates) is not PHP.
            let ci = |pat: &str| at_ci(text, i, end, pat);
            if ci("<?xml") {
                i += 1;
                continue;
            }
            i += if ci("<?php") { 5 } else if at(text, i, end, "<?=") { 3 } else { 2 };
            i = scan_code(text, i, end, spec, Some(RegionEnd::Exact("?>")), out);
            if at(text, i, end, "?>") {
                i += 2;
            }
            continue;
        }
        if markup.html_tags && at(text, i, end, "<") {
            match char_at(text, i + 1, end) {
                // `<!DOCTYPE …>` and stray `<!…>` markup.
                Some('!') => i = skip_block_comment(text, i + 2, end, "<!", ">", false),
                // `<?xml … ?>` processing instruction.
                Some('?') => i = skip_block_comment(text, i + 2, end, "<?", "?>", false),
                Some(c) if c == '/' || is_ident_start(c) => {
                    i = scan_tag(text, i + 1, end, spec, markup, out);
                }
                _ => i += 1,
            }
            continue;
        }
        i += char_at(text, i, end).map_or(1, |c| c.len_utf8());
    }
}

/// YAML: only mapping keys are identifiers. One key per line, taken before
/// the `: ` separator; values, comments and document markers are skipped.
fn scan_yaml_keys(text: &str, out: &mut Vec<Range<usize>>) {
    let mut base = 0;
    for line in text.split('\n') {
        scan_yaml_line(line, base, out);
        base += line.len() + 1;
    }
}

fn scan_yaml_line(line: &str, base: usize, out: &mut Vec<Range<usize>>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] == b'#' {
        return;
    }
    // List markers: `- key: value`.
    while line[i..].starts_with("- ") {
        i += 2;
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
    }
    if i >= bytes.len() {
        return; // `- ` alone on the line: an empty sequence item, no key.
    }
    let key_start;
    let key_end;
    if bytes[i] == b'"' || bytes[i] == b'\'' {
        // Quoted key: color the text between the quotes. Advance by char so
        // non-ASCII keys never split a UTF-8 sequence.
        let quote = bytes[i] as char;
        let mut j = i + 1;
        while j < line.len() {
            let c = line[j..].chars().next().unwrap();
            if c == quote {
                break;
            }
            j += if c == '\\' {
                1 + line[j + 1..].chars().next().map_or(0, |e| e.len_utf8())
            } else {
                c.len_utf8()
            };
        }
        key_start = i + 1;
        key_end = j;
        i = j + 1; // past the closing quote (or EOL)
    } else {
        // Plain key: alphanumerics plus `_-. $` and inner spaces.
        let mut j = i;
        while j < bytes.len() {
            let b = bytes[j];
            let ok = b == b' ' || b == b'_' || b == b'-' || b == b'.' || b == b'$' || b.is_ascii_alphanumeric();
            if !ok {
                break;
            }
            j += 1;
        }
        let mut kend = j;
        while kend > i && bytes[kend - 1] == b' ' {
            kend -= 1;
        }
        if kend == i || bytes[i].is_ascii_digit() {
            return;
        }
        key_start = i;
        key_end = kend;
        i = j;
    }
    // Require `:` followed by a space or the end of the line, so `http://…`
    // values and `::` constructs are not taken for keys.
    let mut k = i;
    while k < bytes.len() && bytes[k] == b' ' {
        k += 1;
    }
    if k < bytes.len() && bytes[k] == b':' && (k + 1 == bytes.len() || bytes[k + 1] == b' ' || bytes[k + 1] == b'\t')
    {
        out.push(base + key_start..base + key_end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;

    fn names(text: &str, language: &str) -> Vec<String> {
        let spec = lang::spec(language).unwrap();
        identifiers(text, spec).into_iter().map(|r| text[r].to_string()).collect()
    }

    #[test]
    fn code_finds_identifiers_in_source_order() {
        let got = names("let total_count = total + count_2;", "rust");
        assert_eq!(got, ["total_count", "total", "count_2"]); // `let` is a keyword
    }

    #[test]
    fn code_skips_comments_and_strings() {
        let text = "// hidden also_hidden\n\
                    let shown = \"str_value\"; /* block_hidden */ let alsoShown = 'c';\n\
                    /* nested /* deep */ still_hidden */\n\
                    let after = 1;";
        let got = names(text, "rust");
        assert_eq!(got, ["shown", "alsoShown", "after"]);
    }

    #[test]
    fn rust_lifetimes_are_not_strings() {
        let text = "fn get<'a>(x: &'a str) -> &'a str { x }\nlet c = 'z';";
        let got = names(text, "rust");
        // No string swallows the body; the lifetime's `a` shows up twice.
        assert!(got.contains(&"x".to_string()));
        assert!(got.contains(&"str".to_string()));
        assert_eq!(got.iter().filter(|n| *n == "a").count(), 3);
        assert!(!got.contains(&"z".to_string()), "char literal skipped");
    }

    #[test]
    fn string_prefixes_are_not_identifiers() {
        assert_eq!(names("doc = f\"{x}\" + r\"y\"", "python"), ["doc"]);
        assert_eq!(names("let s = r\"raw\";", "rust"), ["s"]);
        assert_eq!(names("var s = $\"{name}\"; var t = name;", "csharp"), ["s", "t", "name"]);
    }

    #[test]
    fn number_tails_are_not_identifiers() {
        let got = names("0xFF 1e5 123 foo1", "c");
        assert_eq!(got, ["foo1"]);
    }

    #[test]
    fn unicode_identifiers_and_emoji() {
        let got = names("let 变量 = 1; // 🎉", "rust");
        assert_eq!(got, ["变量"]);
    }

    #[test]
    fn python_strings_and_hash_comments() {
        let text = "name = 'it'\ndoc = '''triple\nhidden'''\n# comment_hidden\nvalue = 1";
        let got = names(text, "python");
        assert_eq!(got, ["name", "doc", "value"]);
    }

    #[test]
    fn markup_scans_tags_and_attributes_not_prose() {
        let text = "<div class=\"box\" id=\"top\">Hello world</div>\n<p data-value=\"x\">Text</p>";
        let got = names(text, "html");
        assert_eq!(got, ["div", "class", "id", "div", "p", "data-value", "p"]);
    }

    #[test]
    fn markup_skips_comments_and_doctype() {
        let text = "<!DOCTYPE html>\n<!-- hidden comment -->\n<div>ok</div>";
        let got = names(text, "html");
        assert_eq!(got, ["div", "div"]);
    }

    #[test]
    fn vue_scans_script_and_template_expressions() {
        let text = "<template>\n  <p>{{ userCount + 1 }}</p>\n</template>\n<script>\nconst userCount = ref(0); // hidden\n</script>";
        let got = names(text, "vue");
        assert_eq!(got, ["template", "p", "userCount", "p", "template", "script", "userCount", "ref", "script"]);
    }

    #[test]
    fn jinja_scans_expressions_not_prose() {
        let text = "{# comment #}\nHello {{ user_name }} {% if debug %}raw prose{% endif %}";
        let got = names(text, "jinja");
        assert_eq!(got, ["user_name", "debug"]);
    }

    #[test]
    fn yaml_keys_only() {
        let text = "name: my-app\nversion: 3\nlink: http://x.io\nlist:\n  - item: one\n  - two\n\"quoted key\": v\n# comment: nope\n---\n";
        let got = names(text, "yaml");
        assert_eq!(got, ["name", "version", "link", "list", "item", "quoted key"]);
    }

    #[test]
    fn fsharp_ml_comments() {
        let text = "let x = 1 (* hidden ( * ) still *) let y = 2";
        let got = names(text, "fsharp");
        assert_eq!(got, ["x", "y"]);
    }

    #[test]
    fn go_keywords_comments_and_raw_strings() {
        // `var`/`func`/`return` are keywords; backtick raw strings keep `\n`
        // literal; runes like 'a' are strings.
        let text = "package main\n// hidden docs\nfunc getUserName() {\n\tvar retries = `raw \\n still raw`\n\tvar ch = 'a'\n\tretries += 1\n}";
        let got = names(text, "go");
        assert_eq!(got, ["main", "getUserName", "retries", "ch", "retries"]);
    }

    #[test]
    fn js_template_strings_and_keywords() {
        let text = "const userName = `hi ${userAge}`; // hidden\nfunction getName() { return userName; }";
        let got = names(text, "javascript");
        assert_eq!(got, ["userName", "getName", "userName"]);
    }

    #[test]
    fn php_pure_code_with_dollar_sigils() {
        // The `$` is part of the scanned name; grouping strips it as a word
        // separator, so `$userName` groups as `user`.
        let text = "<?php\n$userName = $userAge + 1; // hidden\n# also hidden\necho $userName;\n";
        let got = names(text, "php");
        assert_eq!(got, ["$userName", "$userAge", "$userName"]);
    }

    #[test]
    fn php_mixed_with_html_scans_only_code_regions() {
        let text = "<html><body>Hello world</body>\n<?php $totalCount = count($items); ?>\n<p>more prose</p>";
        let got = names(text, "php");
        assert_eq!(got, ["$totalCount", "count", "$items"]);
    }

    #[test]
    fn php_xml_prologue_is_not_a_code_region() {
        let text = "<?xml version=\"1.0\"?>\n<?php $x = 1; ?>";
        let got = names(text, "php");
        assert_eq!(got, ["$x"]);
    }

    #[test]
    fn script_terminator_check_survives_unicode() {
        // `</script` is 8 bytes; probing it at `const` ends mid-`名` — a
        // naive slice would panic. HTML has no keywords, so `const` shows.
        let got = names("<script>const 名称 = 1;</script>", "html");
        assert_eq!(got, ["script", "const", "名称", "script"]);
    }

    #[test]
    fn php_open_tag_probes_survive_unicode() {
        // The `<?xml`/`<?php` probes at `<?é名` end inside `名`.
        let got = names("<?é名\n", "php");
        assert_eq!(got, ["é名"]);
    }

    #[test]
    fn yaml_empty_list_item_at_end_of_line() {
        // `- ` at EOL (also the intermediate state while typing a list):
        // after the markers there is no key, and no panic.
        let got = names("items:\n  - \n", "yaml");
        assert_eq!(got, ["items"]);
    }
}
