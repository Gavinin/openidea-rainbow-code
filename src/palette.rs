//! Group → color: the eight palette slots as hex colors.
//!
//! Colors are pushed to the editor as `set-styled` decorations (API 1.17),
//! which carry their own `#rrggbb` foreground, so they work on every theme —
//! there is no theme-variable indirection. The editor cannot tell the plugin
//! which theme is active, so the user picks the matching palette with the
//! `palette` setting (dark by default).
//!
//! Every color holds ≥ 4.5:1 WCAG contrast against its target background
//! (#2b2b2b dark, white light). Hues are spread around the wheel; both
//! palettes order slots so the first entries read well on their background.

/// Number of palette slots; the `colors` setting clamps to this.
pub const SLOTS: usize = 8;

/// Slot colors for dark editor backgrounds.
/// Hues: yellow 44°, blue 207°, mauve 303°, green 122°, orange 31°,
/// teal 173°, periwinkle 231°, yellow-green 83°.
pub const DARK: [&str; SLOTS] =
    ["#E8BA36", "#359FF4", "#C98BC6", "#54A857", "#E07C10", "#20B2A0", "#8E9CF0", "#9FBF6B"];

/// Slot colors for light editor backgrounds.
/// Hues: blue 212°, purple 282°, green 131°, orange 23°, dark yellow 47°,
/// red 1°, magenta 331°, yellow-green 97°.
pub const LIGHT: [&str; SLOTS] =
    ["#0E4A8E", "#7710A3", "#005910", "#C24A00", "#8A6D07", "#BC5150", "#9B3B6A", "#2F7A01"];

/// The palette the `palette` setting selects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

impl Mode {
    /// Parse the `palette` setting value; anything unknown keeps the default.
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("light") => Self::Light,
            _ => Self::Dark,
        }
    }

    /// The slot color for `slot` (wraps modulo [`SLOTS`]).
    pub fn color(self, slot: usize) -> &'static str {
        let palette = match self {
            Self::Dark => &DARK,
            Self::Light => &LIGHT,
        };
        palette[slot % SLOTS]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_parsing_defaults_to_dark() {
        assert_eq!(Mode::parse(None), Mode::Dark);
        assert_eq!(Mode::parse(Some("dark")), Mode::Dark);
        assert_eq!(Mode::parse(Some(" light ")), Mode::Light);
        assert_eq!(Mode::parse(Some("bogus")), Mode::Dark);
    }

    #[test]
    fn colors_are_hex_and_wrap() {
        for mode in [Mode::Dark, Mode::Light] {
            for slot in 0..SLOTS {
                let c = mode.color(slot);
                assert!(c.starts_with('#') && c.len() == 7, "bad color {c}");
                assert_eq!(c, mode.color(slot + SLOTS), "slot wraps");
            }
        }
    }

    #[test]
    fn slots_are_pairwise_distinct() {
        for palette in [DARK, LIGHT] {
            let mut sorted: Vec<_> = palette.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), SLOTS);
        }
    }
}
