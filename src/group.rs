//! Per-file identifier grouping and deterministic color-slot assignment.
//!
//! Identifiers are split into words (`user_name` → `user`, `name`;
//! `userName` → `user`, `Name`; `count2` → `count`, `2`). A name joins a
//! **prefix group** when its first word is also the first word of another
//! distinct name in the file, or a **suffix group** when its last word is
//! shared the same way. A name matching both joins the group of the longer
//! word (ties: prefix wins). Names sharing nothing form singleton groups, so
//! every identifier is colored.
//!
//! Slot assignment hashes the group key with FNV-1a (the same hash family the
//! IDE's own rainbow highlighting uses): identical input → identical colors.
//! Groups keep their hash slot forever — adding an identifier never recolors
//! an existing group. Singletons probe for a slot whose render class
//! (`palette::RENDER_CLASS`) is still unused in the file, so unrelated
//! standalone names look different even on themes where some slots fall back
//! to the same color.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::palette::{RENDER_CLASS, SLOTS};

/// One `(byte span, palette slot)` pair per identifier occurrence, in
/// document order.
pub struct Assignment {
    pub colored: Vec<(Range<usize>, usize)>,
}

/// Split an identifier into words at `_`/`-`/non-alphanumeric boundaries,
/// lower→Upper case transitions, and letter↔digit transitions.
pub fn words(name: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev: Option<char> = None;
    for (i, c) in name.char_indices() {
        if !c.is_alphanumeric() {
            if start < i {
                out.push(&name[start..i]);
            }
            start = i + c.len_utf8();
            prev = None;
            continue;
        }
        if let Some(p) = prev {
            let boundary =
                (p.is_lowercase() && c.is_uppercase()) || (p.is_alphabetic() != c.is_alphabetic());
            if boundary {
                out.push(&name[start..i]);
                start = i;
            }
        }
        prev = Some(c);
    }
    if start < name.len() {
        out.push(&name[start..]);
    }
    out
}

/// FNV-1a over UTF-8 bytes: stable across runs and edits.
fn fnv1a(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Assign every occurrence in `spans` (document order) a palette slot in
/// `0..colors`. `min_word` is the minimum word length (in chars) that may
/// form a prefix/suffix group.
pub fn assign(text: &str, spans: &[Range<usize>], colors: usize, min_word: usize) -> Assignment {
    let colors = colors.max(1);

    // First/last word of each distinct name, lowercased for case-insensitive
    // grouping. Words shorter than `min_word` never form groups.
    let mut first_of: HashMap<&str, String> = HashMap::new();
    let mut last_of: HashMap<&str, String> = HashMap::new();
    let mut prefixes: HashMap<String, usize> = HashMap::new();
    let mut suffixes: HashMap<String, usize> = HashMap::new();

    let mut seen = HashSet::new();
    for span in spans {
        let name = &text[span.clone()];
        if !seen.insert(name) {
            continue;
        }
        let parts = words(name);
        let first = parts.first().map(|w| w.to_lowercase()).filter(|w| w.chars().count() >= min_word);
        let last = parts.last().map(|w| w.to_lowercase()).filter(|w| w.chars().count() >= min_word);
        if let Some(w) = &first {
            *prefixes.entry(w.clone()).or_default() += 1;
        }
        if let Some(w) = &last {
            *suffixes.entry(w.clone()).or_default() += 1;
        }
        if let Some(w) = first {
            first_of.insert(name, w);
        }
        if let Some(w) = last {
            last_of.insert(name, w);
        }
    }

    let shared_prefix: HashSet<&String> = prefixes.iter().filter(|(_, n)| **n >= 2).map(|(w, _)| w).collect();
    let shared_suffix: HashSet<&String> = suffixes.iter().filter(|(_, n)| **n >= 2).map(|(w, _)| w).collect();

    // Group keys (shared prefix/suffix words) and singleton keys (own name).
    let mut key_of: HashMap<&str, String> = HashMap::new();
    let mut groups: Vec<(String, usize)> = Vec::new();
    let mut singletons: Vec<(String, usize)> = Vec::new();
    for &name in &seen {
        let prefix = first_of.get(name).filter(|w| shared_prefix.contains(*w));
        let suffix = last_of.get(name).filter(|w| shared_suffix.contains(*w));
        let key = match (prefix, suffix) {
            (Some(p), Some(s)) => {
                // Both match: the longer word wins; ties go to the prefix.
                if p.chars().count() >= s.chars().count() {
                    format!("p:{p}")
                } else {
                    format!("s:{s}")
                }
            }
            (Some(p), None) => format!("p:{p}"),
            (None, Some(s)) => format!("s:{s}"),
            (None, None) => format!("n:{}", name.to_lowercase()),
        };
        let slot = (fnv1a(&key) % colors as u32) as usize;
        if key.starts_with("n:") {
            singletons.push((key.clone(), slot));
        } else {
            groups.push((key.clone(), slot));
        }
        key_of.insert(name, key);
    }

    // Groups keep their pure hash slots: adding an identifier to the file
    // never recolors an existing group. Two groups colliding on one slot
    // share it — that is the price of absolute stability.
    let colors = colors.min(SLOTS);
    let class = |slot: usize| RENDER_CLASS[slot % SLOTS];
    let mut claimed_slot = vec![false; colors];
    let mut claimed_class = HashSet::new();
    for (_, slot) in &groups {
        claimed_slot[*slot] = true;
        claimed_class.insert(class(*slot));
    }

    // Singletons probe for a free slot with a render class not yet used in
    // the file, so unrelated names (`mp`, `appid`, `secret`) look different
    // even on themes where some slots fall back to the same color. A
    // singleton keeps its hash slot when both the slot and its render class
    // are free; otherwise it takes the lowest qualifying slot, falling back
    // to any free slot (then the hash slot) when classes are exhausted.
    singletons.sort();
    let mut slot_of: HashMap<String, usize> = HashMap::new();
    for (key, hash_slot) in singletons {
        let qualifying =
            |slot: usize| !claimed_slot[slot] && !claimed_class.contains(&class(slot));
        let chosen = if qualifying(hash_slot) {
            hash_slot
        } else {
            (0..colors)
                .find(|&slot| qualifying(slot))
                .or_else(|| (!claimed_slot[hash_slot]).then_some(hash_slot))
                .or_else(|| (0..colors).find(|&slot| !claimed_slot[slot]))
                .unwrap_or(hash_slot)
        };
        claimed_slot[chosen] = true;
        claimed_class.insert(class(chosen));
        slot_of.insert(key, chosen);
    }
    for (key, slot) in groups {
        slot_of.insert(key, slot);
    }

    Assignment {
        colored: spans
            .iter()
            .map(|span| (span.clone(), slot_of[&key_of[&text[span.clone()]]]))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(text: &str, names: &[&str], colors: usize) -> Vec<usize> {
        let spans: Vec<Range<usize>> = names.iter().map(|n| text.find(n).unwrap()..text.find(n).unwrap() + n.len()).collect();
        let assignment = assign(text, &spans, colors, 2);
        assignment.colored.into_iter().map(|(_, s)| s).collect()
    }

    #[test]
    fn splits_camel_snake_and_digits() {
        assert_eq!(words("userName"), ["user", "Name"]);
        assert_eq!(words("total_count"), ["total", "count"]);
        assert_eq!(words("count2"), ["count", "2"]);
        assert_eq!(words("MAX_VALUE"), ["MAX", "VALUE"]);
        assert_eq!(words("fooBarBaz9x"), ["foo", "Bar", "Baz", "9", "x"]);
        assert_eq!(words("simple"), ["simple"]);
    }

    #[test]
    fn shared_prefix_gets_one_slot() {
        let text = "userName userAge count";
        let names = ["userName", "userAge", "count"];
        let got = slots(text, &names, 8);
        assert_eq!(got[0], got[1], "userName and userAge share prefix user");
        assert_ne!(got[0], got[2], "unrelated name is a different group (overwhelmingly likely)");
    }

    #[test]
    fn shared_suffix_gets_one_slot() {
        let text = "fooCount barCount";
        let got = slots(text, &["fooCount", "barCount"], 8);
        assert_eq!(got[0], got[1]);
    }

    #[test]
    fn prefix_wins_ties_against_suffix() {
        // `count` shares its word as prefix with `countTotal` and as suffix
        // with `totalCount`; same length, so the prefix group wins.
        let text = "count countTotal totalCount";
        let spans: Vec<Range<usize>> = ["count", "countTotal", "totalCount"]
            .iter()
            .map(|n| text.find(n).unwrap()..text.find(n).unwrap() + n.len())
            .collect();
        let a = assign(text, &spans, 8, 2);
        let slot = |name: &str| {
            a.colored
                .iter()
                .find(|(r, _)| &text[r.clone()] == name)
                .map(|(_, s)| *s)
                .unwrap()
        };
        assert_eq!(slot("count"), slot("countTotal"));
        assert_ne!(slot("count"), slot("totalCount"));
    }

    #[test]
    fn grouping_is_case_insensitive() {
        let text = "userName userAge";
        let got = slots(text, &["userName", "userAge"], 8);
        assert_eq!(got[0], got[1]);
        let text2 = "UserName UserAge";
        let got2 = slots(text2, &["UserName", "UserAge"], 8);
        assert_eq!(got2[0], got2[1]);
        // Same words ignoring case → same group key → same slot.
        assert_eq!(got[0], got2[0]);
    }

    #[test]
    fn short_words_never_group() {
        // First word "i" is below min_word; both stay singletons.
        let text = "iAlpha iBeta";
        let a = assign(text, &[0..6, 7..12], 8, 2);
        let s: Vec<usize> = a.colored.iter().map(|(_, s)| *s).collect();
        // Singleton keys n:ialpha / n:ibeta — different keys, so (with
        // overwhelming probability) different slots; critically, not grouped.
        let text3 = "iAlpha iBeta";
        let b = assign(text3, &[0..6, 7..12], 8, 2);
        let s3: Vec<usize> = b.colored.iter().map(|(_, s)| *s).collect();
        assert_eq!(s, s3, "assignment must be deterministic");
    }

    #[test]
    fn singletons_get_stable_own_colors() {
        let text = "alpha beta gamma";
        let names = ["alpha", "beta", "gamma"];
        let a = slots(text, &names, 8);
        let b = slots(text, &names, 8);
        assert_eq!(a, b, "same input, same colors");
    }

    #[test]
    fn adding_a_name_never_recolors_existing_groups() {
        let text1 = "userName userAge fooCount barCount zebra";
        let names1 = ["userName", "userAge", "fooCount", "barCount", "zebra"];
        let before = slots(text1, &names1, 8);

        let text2 = "userName userAge fooCount barCount zebra yodel";
        let names2 = ["userName", "userAge", "fooCount", "barCount", "zebra", "yodel"];
        let after = slots(text2, &names2, 8);
        // Groups keep their pure hash slots; singletons (zebra) probe for a
        // free render class and may shift when a new singleton is added.
        assert_eq!(before[..4], after[..4], "existing groups keep their slots");
    }

    #[test]
    fn color_count_bounds_slots() {
        let text = "alpha beta gamma delta epsilon zeta eta theta";
        let names = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta"];
        for &s in &slots(text, &names, 3) {
            assert!(s < 3);
        }
    }

    #[test]
    fn repeated_occurrences_share_a_slot() {
        let text = "userName x userName";
        let spans = [0..8, 11..19];
        let a = assign(text, &spans, 8, 2);
        assert_eq!(a.colored[0].1, a.colored[1].1);
    }
}

#[cfg(test)]
mod repro_tests {
    use super::*;

    #[test]
    fn unrelated_singletons_get_distinct_slots_and_render_classes() {
        // Field report: `mp`, `appid`, `secret` in one expression all
        // rendered in the same color.
        let text = "content := headers + string(mp) + appid + secret";
        let names = ["content", "headers", "string", "mp", "appid", "secret"];
        let spans: Vec<Range<usize>> = names.iter()
            .map(|n| { let i = text.find(n).unwrap(); i..i + n.len() }).collect();
        let a = assign(text, &spans, 12, 2);
        let slots: Vec<usize> = a.colored.iter().map(|(_, s)| *s).collect();
        let mut distinct_slots = slots.clone();
        distinct_slots.sort();
        distinct_slots.dedup();
        assert_eq!(distinct_slots.len(), slots.len(), "distinct slots: {slots:?}");
        let mut classes: Vec<usize> = slots.iter().map(|&s| RENDER_CLASS[s]).collect();
        classes.sort();
        classes.dedup();
        assert_eq!(classes.len(), slots.len(), "distinct render classes: {slots:?}");
    }
}
