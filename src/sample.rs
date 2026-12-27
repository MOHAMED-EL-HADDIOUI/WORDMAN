//! The document WORDMAN opens with: an op-ed front page laid out on a real
//! 12-column grid (64 px margins, 24 px gutters, 70 px columns, 8 px
//! baseline). Nothing overlaps, everything sits fully inside the page, and
//! the display headline plus the two-column rant become the tallest City View
//! towers.

use crate::assets::builtin_asset;
use crate::layout::{
    col_x, span_w, typo, AMBER, INK, INK_TEXT, MUTED_ON_PAPER, PAPER, RED, TEAL, TEAL_DARK,
};
use crate::model::{Element, ElementKind, FontKind, ImageFrame, ShapeKind};
use egui::{Color32, Context};

/// THE RANT, in full — kept as the source of truth; the two column texts
/// below must concatenate back to exactly this (checked by a test).
#[allow(dead_code)] // only read by tests; the page uses RANT_A/RANT_B
pub const RANT: &str = concat!(
    "When engineers coax a star's worth of fury into a magnetic bottle and hold it there — ",
    "actual physics, actual sweat, actual people who have not slept properly since the funding round — ",
    "and some goblin at the launch-party buffet looks up from his phone and squawks, ",
    "\u{201C}Oh my God, this is JUST like that episode of Black Mirror!\u{201D} ",
    "I want to confiscate every screen he owns and staple a library card to his forehead, ",
    "because that reflex is not a comparison, it is an eviction: the real achievement gets thrown ",
    "out of your skull and replaced by a syndicated mood, your independent processing flattening ",
    "into a pressed record with exactly one groove — wonder in, reference out, wonder in, reference ",
    "out — until you no longer meet the world, you merely recognise it, file it, quote it, and let a ",
    "writers' room do your gasping for you. If your first thought at a miracle is \u{201C}where have ",
    "I seen this?\u{201D} the miracle did not fail. Your imagination was outsourced, pressed flat, ",
    "and handed back to you as content."
);

/// Column 1 of the rant (through "…not a comparison,").
pub const RANT_A: &str = concat!(
    "When engineers coax a star's worth of fury into a magnetic bottle and hold it there \u{2014} actual physics, ",
    "actual sweat, actual people who have not slept properly since the funding round \u{2014} and some goblin ",
    "at the launch-party buffet looks up from his phone and squawks, \u{201C}Oh my God, this is JUST like that ",
    "episode of Black Mirror!\u{201D} I want to confiscate every screen he owns and staple a library card to ",
    "his forehead, because that reflex is not a comparison,",
);

/// Column 2 of the rant ("it is an eviction: …").
pub const RANT_B: &str = concat!(
    "it is an eviction: the real achievement gets thrown out of your skull and replaced by a syndicated ",
    "mood, your independent processing flattening into a pressed record with exactly one groove \u{2014} wonder ",
    "in, reference out, wonder in, reference out \u{2014} until you no longer meet the world, you merely recognise ",
    "it, file it, quote it, and let a writers' room do your gasping for you. If your first thought at ",
    "a miracle is \u{201C}where have I seen this?\u{201D} the miracle did not fail. Your imagination was outsourced, ",
    "pressed flat, and handed back to you as content.",
);

fn push_text(
    els: &mut Vec<Element>,
    next_id: &mut u64,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bg: Color32,
    fg: Color32,
    body: &str,
    size: f32,
    kind: FontKind,
    bold: bool,
    italic: bool,
) {
    let id = *next_id;
    *next_id += 1;
    els.push(Element::text_box(
        id, x, y, w, h, bg, fg, body, size, kind, bold, italic,
    ));
}

fn push_image(
    ctx: &Context,
    els: &mut Vec<Element>,
    next_id: &mut u64,
    tex_counter: &mut u64,
    idx: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    frame: ImageFrame,
) {
    let asset = builtin_asset(idx);
    let name = format!("{}-{}", asset.name, *tex_counter);
    *tex_counter += 1;
    let texture = ctx.load_texture(name, asset.image, egui::TextureOptions::LINEAR);
    let id = *next_id;
    *next_id += 1;
    els.push(
        Element::image_box(id, x, y, w, h, asset.name, texture).with_frame(frame),
    );
}

pub fn sample_document(
    ctx: &Context,
    next_id: &mut u64,
    tex_counter: &mut u64,
) -> Vec<Element> {
    let mut els: Vec<Element> = Vec::new();

    // 1 — Masthead strip: kicker + date on the left, daily_signal badge on
    //     the corner, and a signal-red rule underneath.
    push_text(
        &mut els, next_id, col_x(0), 56.0, span_w(9), 48.0, PAPER, INK_TEXT,
        "OPINION  •  THE ATTENTION ECONOMY  •  FRIDAY, DECEMBER 18",
        typo::MASTHEAD, FontKind::Sans, true, false,
    );
    push_image(
        ctx, &mut els, next_id, tex_counter, 3,
        col_x(10), 48.0, span_w(2), 104.0, ImageFrame::None,
    ); // daily_signal.png badge
    let rule_id = *next_id;
    *next_id += 1;
    els.push(Element::shape_box(
        rule_id, col_x(0), 160.0, span_w(12), 4.0, RED, RED, ShapeKind::Rect, "",
    ));

    // 2 — Giant display headline, three explicit lines in an ink block.
    push_text(
        &mut els, next_id, col_x(0), 176.0, span_w(12), 296.0, INK, PAPER,
        "STOP WATCHING LIFE\nHAPPEN THROUGH\nA RERUN",
        typo::HEADLINE, FontKind::Serif, true, false,
    );

    // 3 — Deck (standfirst) + byline on the 8 px baseline.
    push_text(
        &mut els, next_id, col_x(0), 488.0, span_w(12), 96.0, PAPER, INK_TEXT,
        "Popular media hasn't just entertained you — it has pre-chewed the world for you, one familiar frame at a time.",
        typo::DECK, FontKind::Serif, false, true,
    );
    push_text(
        &mut els, next_id, col_x(0), 592.0, span_w(12), 40.0, PAPER, MUTED_ON_PAPER,
        "BY WORDMAN  •  CITY DESK  •  NO RERUNS WERE CONSULTED",
        typo::BYLINE, FontKind::Mono, true, false,
    );

    // 4 — Hero image (framed) + caption, pull-quote in deep teal beside it.
    push_image(
        ctx, &mut els, next_id, tex_counter, 0,
        col_x(0), 664.0, span_w(7), 424.0, ImageFrame::Ink,
    ); // tv_static_eye.png
    push_text(
        &mut els, next_id, col_x(0), 1096.0, span_w(7), 40.0, PAPER, MUTED_ON_PAPER,
        "THE FEED IS THE STORY: live from the launch-party buffet.",
        typo::CAPTION, FontKind::Sans, false, false,
    );
    push_text(
        &mut els, next_id, col_x(7), 664.0, span_w(5), 200.0, TEAL_DARK, PAPER,
        "\u{201C}Where have I seen this?\u{201D} is not wonder. It is a receipt for outsourced imagination.\n— THE ATTENTION CRISIS DESK",
        typo::PULLQUOTE, FontKind::Serif, true, true,
    );

    // 5 — The rant, split across two columns; column 1 gets the drop cap.
    let rant_a_id = *next_id;
    *next_id += 1;
    els.push(
        Element::text_box(
            rant_a_id, col_x(0), 1168.0, span_w(4), 400.0, PAPER, INK_TEXT,
            RANT_A, typo::BODY, FontKind::Serif, false, false,
        )
        .with_drop_cap(true),
    );
    push_text(
        &mut els, next_id, col_x(4), 1168.0, span_w(4), 400.0, PAPER, INK_TEXT,
        RANT_B, typo::BODY, FontKind::Serif, false, false,
    );

    // 6 — pressed_record.png as a polaroid inset beside column 2.
    push_image(
        ctx, &mut els, next_id, tex_counter, 1,
        col_x(8), 1168.0, span_w(4), 240.0, ImageFrame::Polaroid,
    );
    push_text(
        &mut els, next_id, col_x(8), 1416.0, span_w(4), 40.0, PAPER, MUTED_ON_PAPER,
        "ONE GROOVE, ON REPEAT — the record of the week.",
        typo::CAPTION, FontKind::Sans, false, false,
    );

    // 7 — Footer: the TIP as an amber call-out aligned to the grid.
    let tip_id = *next_id;
    *next_id += 1;
    els.push(Element::text_box(
        tip_id, col_x(0), 1664.0, span_w(12), 56.0, AMBER, INK,
        "TIP: open CITY VIEW — buildings rise with your words.",
        typo::TIP, FontKind::Sans, true, false,
    ));

    els
}

pub const TEMPLATE_NAMES: [&str; 5] = [
    "Op-Ed Front Page",
    "Event Poster",
    "Zine Spread",
    "Magazine Cover",
    "Blank Page",
];

/// Create a starter document for the Templates menu.
pub fn template_document(
    ctx: &Context,
    kind: usize,
    next_id: &mut u64,
    tex_counter: &mut u64,
) -> Vec<Element> {
    if kind == 0 {
        return sample_document(ctx, next_id, tex_counter);
    }
    let mut els = Vec::new();
    match kind {
        1 => {
            // Event poster: giant poster title, badge, image and amber callout.
            push_text(
                &mut els, next_id, col_x(0), 96.0, span_w(12), 416.0, INK, PAPER,
                "MAKE\nSOME\nNOISE", 130.0, FontKind::Serif, true, false,
            );
            push_image(
                ctx, &mut els, next_id, tex_counter, 5,
                col_x(0), 544.0, span_w(7), 568.0, ImageFrame::Tape,
            );
            let badge_id = *next_id;
            *next_id += 1;
            els.push(Element::shape_box(
                badge_id, col_x(8), 576.0, span_w(4), 256.0, RED, egui::Color32::WHITE,
                ShapeKind::Circle, "LIVE!",
            ));
            push_text(
                &mut els, next_id, col_x(8), 872.0, span_w(4), 200.0, PAPER, INK_TEXT,
                "ONE NIGHT ONLY\nDOORS AT EIGHT\nBRING A FRIEND", typo::DECK, FontKind::Mono,
                true, false,
            );
            push_text(
                &mut els, next_id, col_x(0), 1168.0, span_w(12), 120.0, TEAL_DARK, PAPER,
                "THE CITY DESK PRESENTS AN EVENING OF LOUD IDEAS, PRINTED MATTER AND UNREASONABLE OPTIMISM.",
                typo::BODY, FontKind::Sans, true, false,
            );
            push_text(
                &mut els, next_id, col_x(0), 1360.0, span_w(12), 96.0, AMBER, INK,
                "TIP: swap the image, edit this copy, then open CITY VIEW to see your poster rise.",
                typo::TIP, FontKind::Sans, true, false,
            );
        }
        2 => {
            // Zine spread: two columns of copy with a hero strip and taped photo.
            push_text(
                &mut els, next_id, col_x(0), 56.0, span_w(12), 48.0, PAPER, RED,
                "ISSUE 04  •  THE STREET EDITION  •  PRINTED LOCALLY",
                typo::MASTHEAD, FontKind::Sans, true, false,
            );
            let rule_id = *next_id;
            *next_id += 1;
            els.push(Element::shape_box(
                rule_id, col_x(0), 112.0, span_w(12), 4.0, INK, INK, ShapeKind::Rect, "",
            ));
            push_text(
                &mut els, next_id, col_x(0), 144.0, span_w(12), 256.0, PAPER, INK_TEXT,
                "Notes from the\nnight shift", 88.0, FontKind::Serif, true, false,
            );
            push_image(
                ctx, &mut els, next_id, tex_counter, 4,
                col_x(0), 432.0, span_w(8), 376.0, ImageFrame::Polaroid,
            );
            push_text(
                &mut els, next_id, col_x(8), 432.0, span_w(4), 376.0, TEAL_DARK, PAPER,
                "“A city is just a story people agreed to build at street level.”\n— FIELD NOTES",
                typo::PULLQUOTE, FontKind::Serif, true, true,
            );
            push_text(
                &mut els, next_id, col_x(0), 848.0, span_w(4), 456.0, PAPER, INK_TEXT,
                "The first thing you notice is the noise. Not traffic — typewriters, a radio in a window, someone arguing about a headline. The street edits itself in public, one correction at a time.",
                typo::BODY, FontKind::Serif, false, false,
            );
            push_text(
                &mut els, next_id, col_x(4), 848.0, span_w(4), 456.0, PAPER, INK_TEXT,
                "Inside the shop, the page is still wet. Ink on the roller, coffee on the margin, a headline rewritten twice before noon. Nobody asks whether print is dead; they are too busy handing it to the next person.",
                typo::BODY, FontKind::Serif, false, false,
            );
            push_image(
                ctx, &mut els, next_id, tex_counter, 2,
                col_x(8), 848.0, span_w(4), 304.0, ImageFrame::Tape,
            );
            push_text(
                &mut els, next_id, col_x(8), 1168.0, span_w(4), 72.0, PAPER, MUTED_ON_PAPER,
                "LAUNCH NIGHT — the couch can wait.", typo::CAPTION, FontKind::Sans,
                false, false,
            );
            push_text(
                &mut els, next_id, col_x(0), 1616.0, span_w(12), 56.0, AMBER, INK,
                "TIP: open CITY VIEW — buildings rise with your words.",
                typo::TIP, FontKind::Sans, true, false,
            );
        }
        3 => {
            // Magazine cover: masthead, cover lines, big image, issue badge.
            push_text(
                &mut els, next_id, col_x(0), 48.0, span_w(12), 128.0, PAPER, INK_TEXT,
                "WORDMAN", 112.0, FontKind::Sans, true, false,
            );
            push_text(
                &mut els, next_id, col_x(0), 184.0, span_w(8), 64.0, PAPER, RED,
                "THE FUTURE IS A FRONT PAGE", typo::DECK, FontKind::Mono, true, false,
            );
            push_image(
                ctx, &mut els, next_id, tex_counter, 0,
                col_x(0), 280.0, span_w(8), 800.0, ImageFrame::Ink,
            );
            push_text(
                &mut els, next_id, col_x(8), 280.0, span_w(4), 360.0, INK, PAPER,
                "INSIDE:\nSTOP WATCHING\nLIFE HAPPEN", typo::DECK, FontKind::Sans, true, false,
            );
            let badge_id = *next_id;
            *next_id += 1;
            els.push(Element::shape_box(
                badge_id, col_x(8), 704.0, span_w(4), 240.0, AMBER, INK,
                ShapeKind::Rect, "ISSUE 04",
            ));
            push_text(
                &mut els, next_id, col_x(0), 1128.0, span_w(12), 160.0, PAPER, INK_TEXT,
                "Reporting from the desk where the ink never dries and the city keeps rewriting itself.",
                typo::DECK, FontKind::Serif, false, true,
            );
            push_text(
                &mut els, next_id, col_x(0), 1616.0, span_w(12), 56.0, TEAL_DARK, PAPER,
                "THE ATTENTION ECONOMY — SPECIAL ISSUE",
                typo::TIP, FontKind::Sans, true, false,
            );
        }
        _ => {}
    }
    els
}

pub const PRESET_NAMES: [&str; 4] = [
    "Pull quote",
    "Masthead strip",
    "Caption / credit",
    "Amber callout",
];

/// Reusable editorial blocks inserted as single styled text boxes.
pub fn preset_elements(
    kind: usize,
    next_id: &mut u64,
    tex_counter: &mut u64,
) -> Vec<Element> {
    let _ = tex_counter;
    let id = *next_id;
    *next_id += 1;
    let (x, y, w, h, bg, fg, body, size, font, bold, italic): (
        f32,
        f32,
        f32,
        f32,
        Color32,
        Color32,
        &str,
        f32,
        FontKind,
        bool,
        bool,
    ) = match kind {
        0 => (
            col_x(2), 320.0, span_w(8), 176.0, TEAL_DARK, PAPER,
            "“A sharp quote lands harder when it has room to breathe.”\n— ATTRIBUTION",
            typo::PULLQUOTE, FontKind::Serif, true, true,
        ),
        1 => (
            col_x(1), 240.0, span_w(10), 56.0, PAPER, INK_TEXT,
            "OPINION  •  THE ATTENTION ECONOMY", typo::MASTHEAD, FontKind::Sans, true, false,
        ),
        2 => (
            col_x(2), 560.0, span_w(8), 48.0, PAPER, MUTED_ON_PAPER,
            "CAPTION: add a short credit or context line here.", typo::CAPTION, FontKind::Sans,
            false, false,
        ),
        _ => (
            col_x(1), 680.0, span_w(10), 64.0, AMBER, INK,
            "TIP: open CITY VIEW — buildings rise with your words.", typo::TIP, FontKind::Sans,
            true, false,
        ),
    };
    let mut el = Element::text_box(
        id, x, y, w, h, bg, fg, body, size, font, bold, italic,
    );
    if kind == 0 {
        el = el.with_drop_cap(false);
    }
    vec![el]
}

pub const THEME_NAMES: [&str; 4] = ["Zine Desk", "Noir", "Blueprint", "Sunset"];

struct ThemePalette {
    paper: Color32,
    ink: Color32,
    ink_text: Color32,
    muted: Color32,
    accent: Color32,
    accent_dark: Color32,
    red: Color32,
    amber: Color32,
    white: Color32,
}

/// Recolor the document's palette colors in place. Custom colors that are not
/// part of the built-in palette are left untouched.
pub fn apply_theme(elements: &mut [Element], index: usize) {
    let palettes = [
        ThemePalette {
            paper: PAPER,
            ink: INK,
            ink_text: INK_TEXT,
            muted: MUTED_ON_PAPER,
            accent: TEAL,
            accent_dark: TEAL_DARK,
            red: RED,
            amber: AMBER,
            white: Color32::WHITE,
        },
        ThemePalette {
            paper: Color32::from_rgb(231, 226, 212),
            ink: Color32::from_rgb(11, 12, 16),
            ink_text: Color32::from_rgb(20, 21, 26),
            muted: Color32::from_rgb(102, 100, 95),
            accent: Color32::from_rgb(201, 162, 39),
            accent_dark: Color32::from_rgb(92, 74, 16),
            red: Color32::from_rgb(179, 38, 46),
            amber: Color32::from_rgb(216, 164, 49),
            white: Color32::from_rgb(247, 243, 232),
        },
        ThemePalette {
            paper: Color32::from_rgb(217, 230, 242),
            ink: Color32::from_rgb(11, 37, 69),
            ink_text: Color32::from_rgb(16, 42, 67),
            muted: Color32::from_rgb(74, 103, 133),
            accent: Color32::from_rgb(31, 181, 201),
            accent_dark: Color32::from_rgb(11, 85, 99),
            red: Color32::from_rgb(192, 57, 43),
            amber: Color32::from_rgb(242, 169, 0),
            white: Color32::from_rgb(248, 251, 254),
        },
        ThemePalette {
            paper: Color32::from_rgb(245, 230, 211),
            ink: Color32::from_rgb(42, 19, 46),
            ink_text: Color32::from_rgb(50, 26, 53),
            muted: Color32::from_rgb(122, 92, 107),
            accent: Color32::from_rgb(232, 93, 117),
            accent_dark: Color32::from_rgb(122, 35, 64),
            red: Color32::from_rgb(215, 38, 61),
            amber: Color32::from_rgb(255, 183, 3),
            white: Color32::from_rgb(255, 248, 240),
        },
    ];
    let target = &palettes[index % palettes.len()];
    let source = &palettes[0];
    let map = |c: Color32| -> Color32 {
        let rgba = [c.r(), c.g(), c.b(), c.a()];
        let pairs = [
            (source.paper, target.paper),
            (source.ink, target.ink),
            (source.ink_text, target.ink_text),
            (source.muted, target.muted),
            (source.accent, target.accent),
            (source.accent_dark, target.accent_dark),
            (source.red, target.red),
            (source.amber, target.amber),
            (source.white, target.white),
        ];
        for (from, to) in pairs {
            if from.r() == rgba[0]
                && from.g() == rgba[1]
                && from.b() == rgba[2]
                && from.a() == rgba[3]
            {
                return to;
            }
        }
        if rgba == [30, 34, 48, 255] {
            return target.ink;
        }
        c
    };
    for el in elements {
        el.bg = map(el.bg);
        match &mut el.kind {
            ElementKind::Text { fg, runs, .. } => {
                *fg = map(*fg);
                for run in runs.iter_mut() {
                    if let Some(c) = run.fg {
                        run.fg = Some(map(c));
                    }
                }
            }
            ElementKind::Shape { fg, .. } => *fg = map(*fg),
            ElementKind::Image { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{text_job, PAGE_H, PAGE_W};

    fn sample() -> Vec<Element> {
        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        let mut next_id = 1u64;
        let mut tex_counter = 1u64;
        sample_document(&ctx, &mut next_id, &mut tex_counter)
    }

    #[test]
    fn rant_columns_rebuild_the_full_rant() {
        assert_eq!(format!("{} {}", RANT_A, RANT_B), RANT);
    }

    #[test]
    fn sample_sits_inside_the_page() {
        for e in sample() {
            assert!(e.x >= 0.0 && e.y >= 0.0, "element {} hangs off the top-left", e.id);
            assert!(
                e.x + e.w <= PAGE_W && e.y + e.h <= PAGE_H,
                "element {} hangs off the page bottom-right ({}, {} {}x{})",
                e.id, e.x, e.y, e.w, e.h
            );
        }
    }

    #[test]
    fn sample_elements_never_overlap() {
        let els = sample();
        for i in 0..els.len() {
            for j in i + 1..els.len() {
                let (a, b) = (&els[i], &els[j]);
                let hit = a.x < b.x + b.w
                    && b.x < a.x + a.w
                    && a.y < b.y + b.h
                    && b.y < a.y + a.h;
                assert!(!hit, "elements {} and {} overlap", a.id, b.id);
            }
        }
    }

    #[test]
    fn sample_text_never_overflows_its_box() {
        // With the real bundled fonts, every text box must be tall/wide
        // enough for its content — no overflow markers on the sample.
        let fonts =
            egui::epaint::text::Fonts::new(1.0, 2048, crate::brand_font_definitions());
        let mut bad: Vec<String> = Vec::new();
        for scale in [0.15, 0.25, 0.2953, 0.35, 0.4072, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5] {
            for e in sample() {
                if let crate::model::ElementKind::Text {
                    text,
                    font_size,
                    font_kind,
                    bold,
                    italic,
                    fg,
                    align,
                    underline,
                    drop_cap,
                    ..
                } = &e.kind
                {
                    let avail_w = (e.w - 2.0 * typo::TEXT_PAD) * scale;
                    let avail_h = (e.h - 2.0 * typo::TEXT_PAD) * scale;
                    let job = text_job(
                        text, *font_size, *font_kind, *bold, *italic, *underline,
                        *fg, *align, *drop_cap, 0.0, 0.0, avail_w, scale,
                    );
                    let galley = fonts.layout_job(job);
                    if galley.rect.width() > avail_w + 0.5 {
                        bad.push(format!(
                            "element {} at {:.0}% overflows width: text {:.1}px > box {:.1}px",
                            e.id,
                            scale * 100.0,
                            galley.rect.width(),
                            avail_w
                        ));
                    }
                    if galley.rect.height() > avail_h + 0.5 {
                        bad.push(format!(
                            "element {} at {:.0}% overflows height: text {:.1}px > box {:.1}px",
                            e.id,
                            scale * 100.0,
                            galley.rect.height(),
                            avail_h
                        ));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn sample_uses_twelve_column_grid_and_eight_px_baseline() {
        let valid_widths: Vec<f32> = (1..=12).map(span_w).collect();
        let bounds: Vec<f32> = (0..=12).map(col_x).collect();
        for e in sample() {
            assert!(
                bounds.iter().any(|b| (e.x - b).abs() < 0.01),
                "element {} x={} is off the 12-column grid",
                e.id,
                e.x
            );
            assert!(
                valid_widths.iter().any(|w| (e.w - w).abs() < 0.01),
                "element {} width={} is not a column span",
                e.id,
                e.w
            );
            assert!(
                (e.y / 8.0).fract().abs() < 0.01,
                "element {} y={} is off the 8px baseline",
                e.id,
                e.y
            );
        }
    }

    #[test]
    fn sample_text_fills_boxes_without_dead_space() {
        let fonts =
            egui::epaint::text::Fonts::new(1.0, 2048, crate::brand_font_definitions());
        let mut loose: Vec<String> = Vec::new();
        for e in sample() {
            if let crate::model::ElementKind::Text {
                text,
                font_size,
                font_kind,
                bold,
                italic,
                fg,
                align,
                underline,
                drop_cap,
                ..
            } = &e.kind
            {
                let job = text_job(
                    text, *font_size, *font_kind, *bold, *italic, *underline,
                    *fg, *align, *drop_cap, 0.0, 0.0, e.w - 2.0 * typo::TEXT_PAD, 1.0,
                );
                let galley = fonts.layout_job(job);
                let blank = e.h - 2.0 * typo::TEXT_PAD - galley.rect.height();
                if blank > 72.0 {
                    loose.push(format!(
                        "element {} leaves {:.1}px of dead space below text",
                        e.id, blank
                    ));
                }
            }
        }
        assert!(loose.is_empty(), "{}", loose.join("\n"));
    }

    #[test]
    fn templates_are_page_safe() {
        for kind in 0..4 {
            let ctx = egui::Context::default();
            crate::install_fonts(&ctx);
            let mut next_id = 1u64;
            let mut tex_counter = 1u64;
            let els = template_document(&ctx, kind, &mut next_id, &mut tex_counter);
            for e in &els {
                assert!(e.x >= 0.0 && e.y >= 0.0, "template {kind} element {} off top-left", e.id);
                assert!(
                    e.x + e.w <= PAGE_W + 0.01 && e.y + e.h <= PAGE_H + 0.01,
                    "template {kind} element {} off page",
                    e.id
                );
            }
            for i in 0..els.len() {
                for j in i + 1..els.len() {
                    let (a, b) = (&els[i], &els[j]);
                    assert!(
                        !(a.x < b.x + b.w
                            && b.x < a.x + a.w
                            && a.y < b.y + b.h
                            && b.y < a.y + a.h),
                        "template {kind} elements {} and {} overlap",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    #[test]
    fn sample_tallest_towers_are_text() {
        let els = sample();
        let tallest_image = els
            .iter()
            .filter(|e| !e.is_text())
            .map(|e| e.city_height())
            .fold(0.0f32, f32::max);
        let tall_text: Vec<_> = els
            .iter()
            .filter(|e| e.is_text() && e.city_height() > tallest_image)
            .collect();
        assert!(
            tall_text.len() >= 3,
            "headline and both body columns should out-rise images; tallest image={:.1}m",
            tallest_image
        );
        let tallest = els
            .iter()
            .max_by(|a, b| a.city_height().partial_cmp(&b.city_height()).unwrap())
            .unwrap();
        assert!(tallest.is_text(), "the tallest tower must be a text box");
    }
}