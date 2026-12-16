//! WCAG 2.2 contrast on token colours, the measure behind the `DESIGN.md`
//! "Accessibility" gates (`tests/contrast.rs` runs them on four chains).

use super::tokens::Tint;

/// Readable text, placeholders, selected labels, primary-action text.
pub const TEXT_MIN: f64 = 4.5;
/// Control edges, focus rings, accent indicators, data series.
pub const NON_TEXT_MIN: f64 = 3.0;

fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of an opaque colour.
pub fn relative_luminance(color: Tint) -> f64 {
    let [r, g, b] = color.channels();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Unrounded contrast ratio of `foreground` drawn on the opaque `background`.
/// A translucent foreground is composited onto the background first.
pub fn contrast_ratio(foreground: Tint, background: Tint) -> f64 {
    assert!(
        background.is_opaque(),
        "contrast needs an opaque background, got {background}"
    );
    let a = relative_luminance(foreground.over(background));
    let b = relative_luminance(background);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::{contrast_ratio, Tint};

    #[test]
    fn black_on_white_is_21() {
        let ratio = contrast_ratio(Tint::solid(0x000000), Tint::solid(0xFFFFFF));
        assert!((ratio - 21.0).abs() < 1e-9, "{ratio}");
    }

    #[test]
    fn matches_a_measured_design_md_row() {
        // `ink-window-bg` light: #1A1A1A on #F3F3F3 = 15.68.
        let ratio = contrast_ratio(Tint::solid(0x1A1A1A), Tint::solid(0xF3F3F3));
        assert!((ratio - 15.68).abs() < 0.005, "{ratio}");
    }
}
