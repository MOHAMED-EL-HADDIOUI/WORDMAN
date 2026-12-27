//! Design tokens: "IRIX workstation meets zine desk".
//!
//! Every colour, page metric and type size used by the chrome lives here so
//! the look can be tuned in one place instead of as magic numbers.

use egui::Color32;

// ------------------------------------------------------------------ palette

/// Deep ink-navy desk (the app background).
pub const INK: Color32 = Color32::from_rgb(14, 18, 32); // #0E1220
/// Panel surface, one step above the desk.
pub const PANEL: Color32 = Color32::from_rgb(21, 26, 42);
/// Panel highlight (hover, active tool).
pub const PANEL_HI: Color32 = Color32::from_rgb(30, 37, 58);
/// Warm off-white paper.
pub const PAPER: Color32 = Color32::from_rgb(246, 241, 228); // #F6F1E4
/// Paper slightly shaded (gradient bottom, polaroid frames).
pub const PAPER_SHAFT: Color32 = Color32::from_rgb(235, 229, 212);
/// Teal accent (selection, primary actions).
pub const TEAL: Color32 = Color32::from_rgb(31, 181, 201); // #1FB5C9
/// Darker teal for pressed/glow bases.
pub const TEAL_DARK: Color32 = Color32::from_rgb(15, 106, 122);
/// Signal red (destructive, warnings, rules).
pub const RED: Color32 = Color32::from_rgb(229, 50, 59); // #E5323B
/// Amber (call-outs, images).
pub const AMBER: Color32 = Color32::from_rgb(242, 169, 0); // #F2A900
/// Violet (brand gradient midpoint, city palette bridge).
pub const VIOLET: Color32 = Color32::from_rgb(168, 120, 255);
/// Muted text on dark panels.
pub const MUTED: Color32 = Color32::from_rgb(150, 158, 178);
/// Dimmer text on dark panels.
pub const DIM: Color32 = Color32::from_rgb(108, 116, 138);
/// Smart-guide magenta.
pub const MAGENTA: Color32 = Color32::from_rgb(255, 64, 208);
/// Ink text on paper.
pub const INK_TEXT: Color32 = Color32::from_rgb(24, 22, 30);
/// Muted caption/byline ink on paper.
pub const MUTED_ON_PAPER: Color32 = Color32::from_rgb(110, 106, 98);
/// Hairline on dark surfaces.
pub const HAIRLINE: Color32 = Color32::from_rgb(42, 50, 72);

// -------------------------------------------------------------------- page

/// The document page: 12-column grid, 64 px margins, 24 px gutters,
/// 70 px columns. 1232 = 64 + 12*70 + 11*24 + 64.
pub const PAGE_W: f32 = 1232.0;
pub const PAGE_H: f32 = 1788.0;
pub const MARGIN: f32 = 64.0;
pub const GUTTER: f32 = 24.0;
pub const COL: f32 = 70.0;
pub const COLS: usize = 12;

/// Left edge (page coords) of column `i` (0-based), margins included.
pub fn col_x(i: usize) -> f32 {
    MARGIN + i as f32 * (COL + GUTTER)
}
/// Width of a span of `n` columns.
pub fn span_w(n: usize) -> f32 {
    n as f32 * COL + (n - 1) as f32 * GUTTER
}

// ------------------------------------------------------------------- type

/// Type sizes (page pixels) used by the sample document and UI.
pub mod typo {
    pub const MASTHEAD: f32 = 16.0; // Space Grotesk bold, small caps
    pub const HEADLINE: f32 = 76.0; // Libre Baskerville bold, 3 lines
    pub const DECK: f32 = 26.0; // Libre Baskerville italic
    pub const BYLINE: f32 = 13.0; // JetBrains Mono bold
    pub const CAPTION: f32 = 13.0; // Space Grotesk
    pub const PULLQUOTE: f32 = 24.0; // Libre Baskerville italic
    pub const BODY: f32 = 16.0; // Libre Baskerville
    pub const TIP: f32 = 16.0; // Space Grotesk bold
    /// Padding inside every text box (page px, both sides).
    pub const TEXT_PAD: f32 = 10.0;
}

/// Page-pixel line height derived from the type size. Display lines stay
/// tight, while body and UI copy get generous editorial leading.
pub fn line_height_for(size: f32) -> f32 {
    if size >= 48.0 {
        size * 1.08
    } else if size >= 20.0 {
        size * 1.27
    } else if size >= 14.0 {
        size * 1.42
    } else {
        size * 1.35
    }
}

// ------------------------------------------------------------------ spacing

pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
}

pub mod radius {
    pub const SM: f32 = 3.0;
    pub const MD: f32 = 5.0;
    pub const LG: f32 = 8.0;
}

pub mod motion {
    pub const HOVER_SECS: f32 = 0.15;
    pub const DROP_DUR: f32 = 0.35;
    pub const DROP_SPAN: f32 = 0.25;
    pub const DROP_TRAVEL: f32 = 160.0;
}

// ------------------------------------------------------------------- chrome

pub mod chrome {
    pub const RAIL_W: f32 = 46.0;
    pub const INSPECTOR_W: f32 = 292.0;
    /// Below this window width the top bar collapses secondary controls.
    pub const COLLAPSE_W: f32 = 1250.0;
    /// Ruler gutters drawn at the canvas edges.
    pub const RULER: f32 = 20.0;
    /// Selection/hover outline width.
    pub const OUTLINE: f32 = 2.0;
    /// Resize handle square (screen px).
    pub const HANDLE: f32 = 8.0;
    /// Distance from an element edge that counts as "edge" for dragging.
    pub const EDGE_GRAB: f32 = 10.0;
    /// Snap-to-guide distance (screen px).
    pub const GUIDE_TOL: f32 = 5.0;
    /// Desk dot-grid spacing while snapping (page px).
    pub const DOT: f32 = 64.0;
    /// Minimap footprint in the status bar.
    pub const MINIMAP_W: f32 = 40.0;
    pub const MINIMAP_H: f32 = 56.0;
}

/// Window defaults.
pub const WIN_W: f32 = 1440.0;
pub const WIN_H: f32 = 900.0;
pub const WIN_MIN_W: f32 = 1100.0;
pub const WIN_MIN_H: f32 = 700.0;

/// Vertical paper gradient for the page (t = 0 top … 1 bottom).
pub fn mix_paper(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let (a, b) = (PAPER, PAPER_SHAFT);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

/// Brand gradient stops (wordmark, spectrum rule, glow): teal → violet → amber.
pub fn brand(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: Color32, b: Color32, k: f32| Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * k).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * k).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * k).round() as u8,
    );
    if t < 0.5 {
        mix(TEAL, VIOLET, t * 2.0)
    } else {
        mix(VIOLET, AMBER, (t - 0.5) * 2.0)
    }
}