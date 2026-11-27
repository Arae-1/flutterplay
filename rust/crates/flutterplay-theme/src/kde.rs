//! KDE colour scheme files (`*.colors`) and Qt application palette colour mapping.
//!
//! Pure data in, plain strings and structs out. No Qt types.

use std::fmt::Write as _;

use crate::dynamic::faded_text;
use crate::hct::{blue, green, red};
use crate::types::{ColorSet, QtPalette, Scheme};

/// Number of `u32` colour roles in [`QtPalette::to_array`].
pub const PALETTE_ROLE_COUNT: usize = 18;

fn format_rgb(colour: u32) -> String {
    format!("{},{},{}", red(colour), green(colour), blue(colour))
}

fn append_set(out: &mut String, group: &str, set: &ColorSet) {
    let _ = writeln!(out, "[Colors:{group}]");
    for (key, colour) in [
        ("BackgroundNormal", set.background),
        ("BackgroundAlternate", set.alternate_background),
        ("BackgroundActive", set.accent),
        ("BackgroundLink", set.link),
        ("BackgroundVisited", set.visited_link),
        ("BackgroundNegative", set.negative_text),
        ("BackgroundNeutral", set.neutral_text),
        ("BackgroundPositive", set.positive_text),
        ("ForegroundNormal", set.text),
        ("ForegroundInactive", set.secondary_text),
        ("ForegroundActive", set.accent),
        ("ForegroundLink", set.link),
        ("ForegroundVisited", set.visited_link),
        ("ForegroundNegative", set.negative_text),
        ("ForegroundNeutral", set.neutral_text),
        ("ForegroundPositive", set.positive_text),
        ("DecorationFocus", set.accent),
        ("DecorationHover", set.accent),
    ] {
        let _ = writeln!(out, "{key}={}", format_rgb(colour));
    }
    out.push('\n');
}

/// The text of a KDE colour scheme file (`*.colors`) for `scheme`. The platform theme of Kirigami
/// and the desktop styles read colours from this file. All colour sets and the disabled/inactive
/// effects are included so no value falls back to a default.
pub fn file_content(scheme: &Scheme, name: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[General]\nColorScheme={name}\nName={name}\n");
    append_set(&mut out, "View", &scheme.view);
    append_set(&mut out, "Window", &scheme.window);
    append_set(&mut out, "Button", &scheme.button);
    append_set(&mut out, "Selection", &scheme.selection);
    append_set(&mut out, "Tooltip", &scheme.tooltip);
    append_set(&mut out, "Complementary", &scheme.tooltip);
    append_set(&mut out, "Header", &scheme.header);
    // The disabled state fades the text toward the background. The other effects are off.
    let _ = writeln!(
        out,
        "[ColorEffects:Disabled]\n\
         Color=0,0,0\n\
         ColorAmount=0\n\
         ColorEffect=0\n\
         ContrastAmount={:.3}\n\
         ContrastEffect=1\n\
         IntensityAmount=0\n\
         IntensityEffect=0\n",
        scheme.disabled_fade
    );
    out.push_str(
        "[ColorEffects:Inactive]\n\
         ChangeSelectionColor=false\n\
         Color=0,0,0\n\
         ColorAmount=0\n\
         ColorEffect=0\n\
         ContrastAmount=0\n\
         ContrastEffect=0\n\
         Enable=false\n\
         IntensityAmount=0\n\
         IntensityEffect=0\n",
    );
    out
}

/// The Qt application palette colours for `scheme`, including the faded disabled text roles.
pub fn palette(scheme: &Scheme) -> QtPalette {
    QtPalette {
        window: scheme.window.background,
        window_text: scheme.window.text,
        base: scheme.view.background,
        alternate_base: scheme.view.alternate_background,
        text: scheme.view.text,
        placeholder_text: scheme.view.secondary_text,
        button: scheme.button.background,
        button_text: scheme.button.text,
        highlight: scheme.selection.background,
        highlighted_text: scheme.selection.text,
        link: scheme.window.link,
        link_visited: scheme.window.visited_link,
        tooltip_base: scheme.tooltip.background,
        tooltip_text: scheme.tooltip.text,
        bright_text: scheme.window.text,
        disabled_window_text: faded_text(
            scheme.window.text,
            scheme.window.background,
            scheme.disabled_fade,
        ),
        disabled_text: faded_text(
            scheme.view.text,
            scheme.view.background,
            scheme.disabled_fade,
        ),
        disabled_button_text: faded_text(
            scheme.button.text,
            scheme.button.background,
            scheme.disabled_fade,
        ),
    }
}

impl QtPalette {
    /// Returns the 18 palette roles in fixed positional order for C++ FFI transfer.
    pub fn to_array(self) -> [u32; PALETTE_ROLE_COUNT] {
        [
            self.window,
            self.window_text,
            self.base,
            self.alternate_base,
            self.text,
            self.placeholder_text,
            self.button,
            self.button_text,
            self.highlight,
            self.highlighted_text,
            self.link,
            self.link_visited,
            self.tooltip_base,
            self.tooltip_text,
            self.bright_text,
            self.disabled_window_text,
            self.disabled_text,
            self.disabled_button_text,
        ]
    }
}
