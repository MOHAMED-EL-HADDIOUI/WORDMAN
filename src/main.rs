//! WORDMAN — a free-form word editor with a 3D City View.
//!
//! "IRIX workstation meets zine desk": deep ink-navy chrome, chunky
//! bevelled controls, a warm paper page, and a software-rendered city that
//! rises out of every page element. All design tokens live in `layout.rs`.

mod assets;
mod city;
mod export;
mod layout;
mod mcp;
mod model;
mod persist;
mod sample;

use city::{Camera, CitySnapshot, V3, CITY_POS, CITY_TARGET};
use layout as L;
use model::{
    apply_text_run_patch, clear_text_run_range, normalize_text_runs, text_job, text_job_runs,
    text_run_at, Element, ElementKind, FontKind, ImageFit, ImageFrame, ShapeKind, TextRun,
    TextRunPatch, PAGE_H, PAGE_W,
};
use std::sync::Arc;
use std::time::Instant;

// ------------------------------------------------------------------- modes

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Editor,
    Entering,
    City,
    Leaving,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ToolbarAct {
    None,
    EnterCity,
    BackToEditor,
    AddTextCenter,
    AddImage(usize),
    AddShape(usize),
    Fit,
    ActualSize,
    Undo,
    Redo,
    Save,
    ResetSample,
    NewDocument,
    OpenDialog,
    SaveAsDialog,
    OpenRecent(std::path::PathBuf),
    RecoverBackup,
    ImportMarkdown,
    ExportMarkdown,
    ExportPagePng,
    ExportPagePdf,
    ExportCityPng,
    Template(usize),
    Theme(usize),
    Preset(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileDialogMode {
    OpenDocument,
    SaveDocumentAs,
    ImportMarkdown,
    ExportMarkdown,
    ExportPagePng,
    ExportPagePdf,
    ExportCityPng,
    ReplaceImage(u64),
}

struct FileDialog {
    mode: FileDialogMode,
    dir: std::path::PathBuf,
    dir_input: String,
    filename: String,
    error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportKind {
    PagePng,
    PagePdf,
    CityPng,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportPhase {
    Request,
    Waiting,
}

struct ExportJob {
    kind: ExportKind,
    path: std::path::PathBuf,
    /// (doc x, doc y, width, height) tiles for page export.
    tiles: Vec<(u32, u32, u32, u32)>,
    tile_idx: usize,
    image: Option<image::RgbaImage>,
    phase: ExportPhase,
    orig_zoom: f32,
    orig_pan: egui::Vec2,
    orig_user_zoomed: bool,
    orig_selected: Option<u64>,
    orig_edit_mode: Option<u64>,
    orig_drop_in: Option<f32>,
    orig_presentation: bool,
    reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
}

struct CityRecording {
    path: std::path::PathBuf,
    duration: f32,
    interval: f32,
    max_frames: usize,
    elapsed: f32,
    next_capture: f32,
    waiting: bool,
    frames: Vec<image::RgbaImage>,
    orig_camera: Camera,
    orig_cinema: bool,
    orig_presentation: bool,
    reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Text,
    Image,
    Hand,
}

struct CamAnim {
    from_pos: V3,
    to_pos: V3,
    from_yaw: f32,
    from_pitch: f32,
    to_yaw: f32,
    to_pitch: f32,
    t: f32,
    dur: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropAct {
    None,
    Delete,
    Duplicate,
    BringFront,
    SendBack,
    CenterPage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MultiAct {
    None,
    AlignLeft,
    AlignHCenter,
    AlignRight,
    AlignTop,
    AlignVCenter,
    AlignBottom,
    DistributeH,
    DistributeV,
}

/// Launch "drop-in" animation: each element falls onto the page with a
/// stagger; ~600 ms total. Skipped on resize and after City View trips.
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

fn font_ui(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(Arc::from("ui")))
}

fn font_bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(Arc::from("bold")))
}

fn font_mono(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

/// Apply the "IRIX workstation meets zine desk" theme to egui widgets.
fn install_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = L::PANEL;
    v.window_fill = L::PANEL;
    v.extreme_bg_color = L::INK;
    v.faint_bg_color = L::PANEL_HI;
    v.window_stroke = egui::Stroke::new(1.0_f32, L::HAIRLINE);
    v.window_rounding = egui::Rounding::same(L::radius::LG);
    v.menu_rounding = egui::Rounding::same(L::radius::MD);
    v.selection.bg_fill = L::TEAL_DARK;
    v.selection.stroke = egui::Stroke::new(1.0_f32, L::TEAL);
    v.hyperlink_color = L::TEAL;
    v.error_fg_color = L::RED;
    v.warn_fg_color = L::AMBER;
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let widget = |fill: egui::Color32,
                   border: egui::Color32,
                   fg: egui::Color32|
     -> egui::style::WidgetVisuals {
        egui::style::WidgetVisuals {
            bg_fill: fill,
            weak_bg_fill: fill,
            bg_stroke: egui::Stroke::new(1.0_f32, border),
            rounding: egui::Rounding::same(L::radius::SM),
            fg_stroke: egui::Stroke::new(1.0_f32, fg),
            expansion: 0.0,
        }
    };
    v.widgets.noninteractive = widget(L::PANEL, L::HAIRLINE, L::PAPER);
    v.widgets.inactive = widget(
        L::PANEL_HI,
        egui::Color32::from_rgb(46, 58, 86),
        L::PAPER,
    );
    v.widgets.hovered = widget(L::TEAL_DARK, L::TEAL, egui::Color32::WHITE);
    v.widgets.active = widget(L::TEAL_DARK, L::TEAL, egui::Color32::WHITE);
    v.widgets.open = widget(L::PANEL_HI, L::TEAL, L::PAPER);
    style.visuals = v;

    style.spacing.item_spacing = egui::vec2(L::space::SM - 2.0, L::space::SM - 2.0);
    style.spacing.button_padding = egui::vec2(L::space::SM, L::space::XS);
    style.spacing.interact_size = egui::vec2(34.0, 26.0);
    style.spacing.slider_width = 118.0;
    style.spacing.combo_width = 112.0;
    style.text_styles.insert(
        egui::TextStyle::Body,
        font_ui(12.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        font_bold(11.5),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        font_ui(10.5),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        font_mono(11.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        font_bold(15.0),
    );
    ctx.set_style(style);
}

/// Chunky bevelled SGI-style push button.
fn paint_bevel_button(
    ui: &mut egui::Ui,
    label: &str,
    min_width: f32,
    active: bool,
    danger: bool,
) -> egui::Response {
    let pilcrow = font_bold(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), pilcrow.clone(), egui::Color32::WHITE);
    let w = (galley.size().x + 20.0).max(min_width);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let (fill, border, fg) = if danger {
            (
                if hovered {
                    egui::Color32::from_rgb(244, 72, 80)
                } else {
                    L::RED
                },
                egui::Color32::from_rgb(255, 142, 148),
                egui::Color32::WHITE,
            )
        } else if active {
            (
                if hovered { L::TEAL } else { L::TEAL_DARK },
                L::TEAL,
                egui::Color32::WHITE,
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(38, 50, 78),
                L::TEAL_DARK,
                L::PAPER,
            )
        } else {
            (
                L::PANEL_HI,
                egui::Color32::from_rgb(46, 58, 86),
                L::PAPER,
            )
        };
        let painter = ui.painter();
        painter.rect_filled(rect, egui::Rounding::same(4.0), fill);
        painter.rect_stroke(
            rect,
            egui::Rounding::same(4.0),
            egui::Stroke::new(1.0_f32, border),
        );
        // Bevel: light top/left lip, dark bottom/right lip (inverted on press).
        let inner = rect.shrink(1.6);
        let hi = if pressed {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42)
        };
        let lo = egui::Color32::from_rgba_unmultiplied(0, 0, 0, 105);
        painter.line_segment(
            [
                egui::pos2(inner.left(), inner.bottom()),
                egui::pos2(inner.left(), inner.top()),
            ],
            egui::Stroke::new(1.0_f32, hi),
        );
        painter.line_segment(
            [
                egui::pos2(inner.left(), inner.top()),
                egui::pos2(inner.right(), inner.top()),
            ],
            egui::Stroke::new(1.0_f32, hi),
        );
        painter.line_segment(
            [
                egui::pos2(inner.right(), inner.top()),
                egui::pos2(inner.right(), inner.bottom()),
            ],
            egui::Stroke::new(1.0_f32, lo),
        );
        painter.line_segment(
            [
                egui::pos2(inner.left(), inner.bottom()),
                egui::pos2(inner.right(), inner.bottom()),
            ],
            egui::Stroke::new(1.0_f32, lo),
        );
        let text_galley = painter.layout_no_wrap(label.to_owned(), pilcrow, fg);
        let pos = rect.center() - text_galley.size() / 2.0;
        painter.galley(pos, text_galley, fg);
    }
    resp
}

fn bevel_button(ui: &mut egui::Ui, label: &str, min_width: f32, active: bool) -> egui::Response {
    paint_bevel_button(ui, label, min_width, active, false)
}

fn danger_button(ui: &mut egui::Ui, label: &str, min_width: f32) -> egui::Response {
    paint_bevel_button(ui, label, min_width, false, true)
}

fn inspector_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(L::space::XS);
    ui.label(
        egui::RichText::new(text)
            .font(font_bold(10.5))
            .color(L::TEAL),
    );
}

fn swatch_button(ui: &mut egui::Ui, color: egui::Color32, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, egui::Rounding::same(3.0), color);
    let border = if selected {
        L::TEAL
    } else if resp.hovered() {
        L::PAPER
    } else {
        L::HAIRLINE
    };
    painter.rect_stroke(
        rect,
        egui::Rounding::same(3.0),
        egui::Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border),
    );
    resp.on_hover_text(format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b()))
}

/// Clamp a normalized `[u0, v0, u1, v1]` crop rectangle to a valid minimum size.
fn sanitize_image_crop(crop: Option<[f32; 4]>) -> [f32; 4] {
    let Some([u0, v0, u1, v1]) = crop else {
        return [0.0, 0.0, 1.0, 1.0];
    };
    let u0 = u0.clamp(0.0, 0.98);
    let v0 = v0.clamp(0.0, 0.98);
    let u1 = u1.clamp((u0 + 0.02).min(1.0), 1.0);
    let v1 = v1.clamp((v0 + 0.02).min(1.0), 1.0);
    [u0, v0, u1, v1]
}

/// Red "overflow ▼" pill at the bottom-right of a text element. The triangle
/// is painted as a shape so it never depends on a font fallback glyph.
fn draw_overflow_marker(painter: &egui::Painter, el_rect: egui::Rect, zoom: f32) {
    let pill_font = font_bold((9.0 * zoom).clamp(8.5, 10.0));
    let pill_galley = painter.layout_no_wrap("overflow".to_owned(), pill_font, L::RED);
    let pill_w = pill_galley.size().x + 23.0;
    let pill_h = pill_galley.size().y + 4.0;
    let pill = egui::Rect::from_min_size(
        el_rect.max - egui::vec2(pill_w + 3.0, pill_h + 3.0),
        egui::vec2(pill_w, pill_h),
    );
    painter.rect_filled(
        pill,
        egui::Rounding::same(3.0),
        egui::Color32::from_rgba_unmultiplied(10, 13, 22, 232),
    );
    painter.rect_stroke(
        pill,
        egui::Rounding::same(3.0),
        egui::Stroke::new(1.0_f32, L::RED),
    );
    painter.galley(pill.min + egui::vec2(6.0, 2.0), pill_galley, L::RED);
    let tx = pill.right() - 9.5;
    let ty = pill.center().y;
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(tx - 3.5, ty - 2.5),
            egui::pos2(tx + 3.5, ty - 2.5),
            egui::pos2(tx, ty + 2.5),
        ],
        L::RED,
        egui::Stroke::NONE,
    ));
}

// ------------------------------------------------------------------ shapes

fn draw_shape(
    painter: &egui::Painter,
    rect: egui::Rect,
    shape: ShapeKind,
    fill: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.5_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 100));
    let r = rect.shrink(3.0);
    match shape {
        ShapeKind::Rect => {
            painter.rect_filled(r, egui::Rounding::same(8.0), fill);
            painter.rect_stroke(r, egui::Rounding::same(8.0), stroke);
        }
        ShapeKind::Circle => {
            let rad = r.width().min(r.height()) / 2.0;
            painter.circle_filled(r.center(), rad, fill);
            painter.circle_stroke(r.center(), rad, stroke);
        }
        ShapeKind::Arrow => {
            let shaft_h = r.height() * 0.42;
            let shaft = egui::Rect::from_min_size(
                egui::pos2(r.left(), r.center().y - shaft_h / 2.0),
                egui::vec2(r.width() * 0.62, shaft_h),
            );
            painter.rect_filled(shaft, egui::Rounding::ZERO, fill);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(r.left() + r.width() * 0.55, r.top()),
                    egui::pos2(r.right(), r.center().y),
                    egui::pos2(r.left() + r.width() * 0.55, r.bottom()),
                ],
                fill,
                stroke,
            ));
        }
        ShapeKind::Star => {
            let c = r.center();
            let outer = r.width().min(r.height()) / 2.0;
            let inner = outer * 0.48;
            let mut pts: Vec<egui::Pos2> = Vec::new();
            for i in 0..10 {
                let ang = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / 5.0;
                let rad = if i % 2 == 0 { outer } else { inner } as f64;
                pts.push(egui::pos2(
                    c.x + (ang.cos() * rad) as f32,
                    c.y + (ang.sin() * rad) as f32,
                ));
            }
            for i in 0..10 {
                painter.add(egui::Shape::convex_polygon(
                    vec![c, pts[i], pts[(i + 1) % 10]],
                    fill,
                    egui::Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
    }
}

// ------------------------------------------------------------------ brand

/// The app icon: three city towers rising out of a page of text.
fn draw_logo_tile(painter: &egui::Painter, r: egui::Rect) {
    painter.rect_filled(r, egui::Rounding::same(9.0), egui::Color32::from_rgb(10, 13, 22));
    painter.rect_stroke(
        r,
        egui::Rounding::same(9.0),
        egui::Stroke::new(1.5_f32, egui::Color32::from_rgba_unmultiplied(L::TEAL.r(), L::TEAL.g(), L::TEAL.b(), 175)),
    );
    let s = r.width() / 36.0; // design space is 36×36
    let p = |x: f32, y: f32| egui::pos2(r.left() + x * s, r.top() + y * s);
    // low sun
    painter.circle_filled(p(28.5, 8.5), 2.6 * s, L::AMBER);
    // towers (their bases sit on the page top)
    let tower = |x0: f32, y0: f32, x1: f32, col: egui::Color32| {
        painter.rect_filled(
            egui::Rect::from_two_pos(p(x0, y0), p(x1, 24.0)),
            egui::Rounding::same(1.0 * s),
            col,
        );
    };
    tower(8.0, 12.0, 12.5, L::TEAL);
    tower(14.0, 6.5, 19.0, L::AMBER);
    tower(20.5, 15.0, 25.0, L::VIOLET);
    // the page
    painter.rect_filled(
        egui::Rect::from_two_pos(p(5.5, 24.0), p(30.5, 30.5)),
        egui::Rounding::same(1.5 * s),
        L::PAPER,
    );
    // text lines on the page
    painter.rect_filled(
        egui::Rect::from_two_pos(p(8.5, 26.0), p(22.0, 27.2)),
        egui::Rounding::ZERO,
        egui::Color32::from_rgb(118, 114, 106),
    );
    painter.rect_filled(
        egui::Rect::from_two_pos(p(8.5, 28.0), p(17.0, 29.2)),
        egui::Rounding::ZERO,
        egui::Color32::from_rgb(150, 146, 138),
    );
}

/// "WORDMAN" as a gradient wordmark: one LayoutJob section per letter,
/// coloured along the brand gradient, with a little tracking.
fn wordmark(ui: &mut egui::Ui, size: f32) {
    let text = "WORDMAN";
    let n = text.chars().count();
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = 600.0;
    for (i, ch) in text.chars().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        job.append(
            &ch.to_string(),
            if i == 0 { 0.0 } else { size * 0.1 },
            egui::TextFormat {
                font_id: model::text_font_id(FontKind::Sans, true, size),
                color: L::brand(t),
                ..Default::default()
            },
        );
    }
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.rect.size(), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::galley(rect.min, galley, egui::Color32::WHITE));
}

/// The big glowing "ENTER CITY VIEW" button (custom-painted, always the
/// right-most item in the top bar so it can never be clipped).
fn enter_city_button(ui: &mut egui::Ui, label: &str, glowing: bool) -> bool {
    let size = egui::vec2(232.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    let hovered = resp.hovered() && glowing;
    if glowing {
        painter.rect_filled(
            rect.expand(5.0),
            egui::Rounding::same(12.0),
            egui::Color32::from_rgba_unmultiplied(L::TEAL.r(), L::TEAL.g(), L::TEAL.b(), if hovered { 30 } else { 16 }),
        );
        painter.rect_filled(
            rect.expand(2.5),
            egui::Rounding::same(10.0),
            egui::Color32::from_rgba_unmultiplied(L::TEAL.r(), L::TEAL.g(), L::TEAL.b(), if hovered { 52 } else { 34 }),
        );
    }
    let base = if !glowing {
        L::PANEL_HI
    } else if hovered {
        L::TEAL
    } else {
        L::TEAL_DARK
    };
    painter.rect_filled(rect, egui::Rounding::same(7.0), base);
    painter.rect_stroke(
        rect,
        egui::Rounding::same(7.0),
        egui::Stroke::new(
            1.2_f32,
            egui::Color32::from_rgba_unmultiplied(150, 240, 255, if glowing { 200 } else { 50 }),
        ),
    );
    // Chunky bevelled lip.
    let inner = rect.shrink(2.0);
    let hi = egui::Color32::from_rgba_unmultiplied(255, 255, 255, if glowing { 70 } else { 25 });
    let lo = egui::Color32::from_rgba_unmultiplied(0, 0, 0, if glowing { 110 } else { 60 });
    painter.line_segment(
        [egui::pos2(inner.left(), inner.bottom()), egui::pos2(inner.left(), inner.top())],
        egui::Stroke::new(1.0_f32, hi),
    );
    painter.line_segment(
        [egui::pos2(inner.left(), inner.top()), egui::pos2(inner.right(), inner.top())],
        egui::Stroke::new(1.0_f32, hi),
    );
    painter.line_segment(
        [egui::pos2(inner.right(), inner.top()), egui::pos2(inner.right(), inner.bottom())],
        egui::Stroke::new(1.0_f32, lo),
    );
    painter.line_segment(
        [egui::pos2(inner.left(), inner.bottom()), egui::pos2(inner.right(), inner.bottom())],
        egui::Stroke::new(1.0_f32, lo),
    );
    // tiny skyline icon
    let ix = rect.left() + 14.0;
    let iy = rect.center().y + 8.0;
    let ic = if glowing {
        egui::Color32::WHITE
    } else {
        L::DIM
    };
    for (dx, h) in [(0.0f32, 10.0f32), (6.0, 16.0), (12.0, 7.0)] {
        painter.rect_filled(
            egui::Rect::from_min_size(egui::pos2(ix + dx, iy - h), egui::vec2(4.0, h)),
            egui::Rounding::ZERO,
            ic,
        );
    }
    painter.text(
        rect.center() + egui::vec2(11.0, 0.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(13.0, egui::FontFamily::Name(Arc::from("bold"))),
        if glowing {
            egui::Color32::WHITE
        } else {
            L::DIM
        },
    );
    resp.clicked()
}

/// Gradient spectrum rule (brand underline).
fn spectrum_rule(painter: &egui::Painter, r: egui::Rect) {
    let segs = 72;
    let sw = r.width() / segs as f32;
    for i in 0..segs {
        let t = i as f32 / (segs - 1) as f32;
        let fade = (i.min(segs - 1 - i) as f32 / 8.0).clamp(0.0, 1.0);
        let c = L::brand(t);
        painter.line_segment(
            [
                egui::pos2(r.left() + i as f32 * sw, r.bottom() - 1.0),
                egui::pos2(r.left() + (i + 1) as f32 * sw + 0.6, r.bottom() - 1.0),
            ],
            egui::Stroke::new(
                2.0_f32,
                egui::Color32::from_rgba_unmultiplied(
                    c.r(),
                    c.g(),
                    c.b(),
                    (255.0 * (0.2 + 0.8 * fade)) as u8,
                ),
            ),
        );
    }
}

// ------------------------------------------------------------- rail icons

fn icon_cursor(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    // classic arrow-pointer outline (lines keep it convex-free)
    let pts = [
        c + egui::vec2(-5.0, -7.0),
        c + egui::vec2(-5.0, 6.5),
        c + egui::vec2(-1.6, 3.6),
        c + egui::vec2(0.4, 7.6),
        c + egui::vec2(2.9, 6.4),
        c + egui::vec2(0.9, 2.4),
        c + egui::vec2(5.2, 2.0),
    ];
    let st = egui::Stroke::new(1.6_f32, col);
    for w in pts.windows(2) {
        painter.add(egui::Shape::line(vec![w[0], w[1]], st));
    }
    painter.add(egui::Shape::line(vec![pts[6], pts[0]], st));
}

fn icon_text(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    painter.text(
        c + egui::vec2(0.0, -1.0),
        egui::Align2::CENTER_CENTER,
        "T",
        egui::FontId::new(16.0, egui::FontFamily::Name(Arc::from("bold"))),
        col,
    );
}

fn icon_image(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    let r = egui::Rect::from_center_size(c, egui::vec2(15.0, 12.0));
    painter.rect_stroke(r, egui::Rounding::same(2.0), egui::Stroke::new(1.5_f32, col));
    painter.add(egui::Shape::convex_polygon(
        vec![
            r.min + egui::vec2(2.0, r.height() - 2.0),
            r.min + egui::vec2(6.0, r.height() * 0.42),
            r.min + egui::vec2(9.5, r.height() - 2.0),
        ],
        col,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            r.min + egui::vec2(7.0, r.height() - 2.0),
            r.min + egui::vec2(10.5, r.height() * 0.55),
            r.max - egui::vec2(2.0, r.height() - 2.0),
        ],
        col,
        egui::Stroke::NONE,
    ));
    painter.circle_filled(r.min + egui::vec2(11.0, 3.6), 1.6, col);
}

fn icon_hand(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    // palm + four fingers + thumb, chunky SGI style
    painter.rect_filled(
        egui::Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(10.0, 9.0)),
        egui::Rounding::same(2.5),
        col,
    );
    for i in 0..4 {
        painter.rect_filled(
            egui::Rect::from_center_size(
                c + egui::vec2(-3.9 + i as f32 * 2.6, -4.6),
                egui::vec2(1.9, 6.0),
            ),
            egui::Rounding::same(1.0),
            col,
        );
    }
    painter.rect_filled(
        egui::Rect::from_center_size(c + egui::vec2(6.2, 1.0), egui::vec2(2.0, 5.0)),
        egui::Rounding::same(1.0),
        col,
    );
}

// ------------------------------------------------------------------ fonts

/// Bundled OFL fonts (assets/fonts/, embedded with include_bytes! so the
/// build works offline): Space Grotesk for UI, Libre Baskerville for the
/// op-ed, JetBrains Mono for numbers. egui slants glyphs for italics, so no
/// italic faces are needed.
pub fn brand_font_definitions() -> egui::FontDefinitions {
    let mut defs = egui::FontDefinitions::default();
    let mut font = |name: &str, bytes: &'static [u8]| {
        defs.font_data
            .insert(name.to_owned(), egui::FontData::from_static(bytes));
    };
    font("SpaceGrotesk-400", include_bytes!("../assets/fonts/SpaceGrotesk-400.ttf"));
    font("SpaceGrotesk-500", include_bytes!("../assets/fonts/SpaceGrotesk-500.ttf"));
    font("SpaceGrotesk-700", include_bytes!("../assets/fonts/SpaceGrotesk-700.ttf"));
    font(
        "LibreBaskerville-400",
        include_bytes!("../assets/fonts/LibreBaskerville-400.ttf"),
    );
    font(
        "LibreBaskerville-700",
        include_bytes!("../assets/fonts/LibreBaskerville-700.ttf"),
    );
    font("JetBrainsMono-400", include_bytes!("../assets/fonts/JetBrainsMono-400.ttf"));
    font("JetBrainsMono-700", include_bytes!("../assets/fonts/JetBrainsMono-700.ttf"));
    let mut fam = |name: &str, fonts: &[&str]| {
        defs.families.insert(
            egui::FontFamily::Name(Arc::from(name)),
            fonts.iter().map(|s| s.to_string()).collect(),
        );
    };
    fam("ui", &["SpaceGrotesk-500", "SpaceGrotesk-400", "Ubuntu-Light"]);
    fam("bold", &["SpaceGrotesk-700", "SpaceGrotesk-500", "Ubuntu-Light"]);
    fam("serif", &["LibreBaskerville-400", "Ubuntu-Light"]);
    fam("serif-bold", &["LibreBaskerville-700", "SpaceGrotesk-700"]);
    fam("mono-bold", &["JetBrainsMono-700", "Hack"]);
    if let Some(list) = defs.families.get_mut(&egui::FontFamily::Proportional) {
        list.insert(0, "SpaceGrotesk-400".to_owned());
    }
    if let Some(list) = defs.families.get_mut(&egui::FontFamily::Monospace) {
        list.insert(0, "JetBrainsMono-400".to_owned());
    }
    defs
}

fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(brand_font_definitions());
}

// ---------------------------------------------------------- canvas helpers

/// Draw a texture inside `dest` according to its image fit, as one mesh.
fn paint_image(
    painter: &egui::Painter,
    dest: egui::Rect,
    tex: &egui::TextureHandle,
    fit: ImageFit,
    crop: Option<[f32; 4]>,
) {
    let [tw, th] = tex.size();
    if tw == 0 || th == 0 || dest.width() < 1.0 || dest.height() < 1.0 {
        return;
    }
    let [u0, v0, u1, v1] = sanitize_image_crop(crop);
    let crop_w = (u1 - u0).max(0.02);
    let crop_h = (v1 - v0).max(0.02);
    let sw = tw as f32 * crop_w;
    let sh = th as f32 * crop_h;
    let r = match fit {
        ImageFit::Cover => {
            let scale = (dest.width() / sw).max(dest.height() / sh);
            egui::Rect::from_center_size(
                dest.center(),
                egui::vec2(sw * scale, sh * scale),
            )
        }
        ImageFit::Stretch => dest,
        ImageFit::Contain => {
            let scale = (dest.width() / sw).min(dest.height() / sh);
            egui::Rect::from_center_size(
                dest.center(),
                egui::vec2(sw * scale, sh * scale),
            )
        }
    };
    let uvs = [
        egui::pos2(u0, v0),
        egui::pos2(u1, v0),
        egui::pos2(u1, v1),
        egui::pos2(u0, v1),
    ];
    let pts = [
        egui::pos2(r.left(), r.top()),
        egui::pos2(r.right(), r.top()),
        egui::pos2(r.right(), r.bottom()),
        egui::pos2(r.left(), r.bottom()),
    ];
    let mut mesh = egui::epaint::Mesh::default();
    mesh.texture_id = tex.id();
    for (p, uv) in pts.iter().zip(uvs.iter()) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv: *uv,
            color: egui::Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    if fit == ImageFit::Cover {
        painter
            .with_clip_rect(dest.intersect(painter.clip_rect()))
            .add(egui::Shape::mesh(mesh));
    } else {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Strips of an element rect that hang outside the page (for the hatch).
fn overhang_strips(el: egui::Rect, page: egui::Rect) -> Vec<egui::Rect> {
    let mut v = Vec::new();
    if el.left() < page.left() {
        let w = (el.right().min(page.left()) - el.left()).max(0.0);
        if w > 0.5 {
            v.push(egui::Rect::from_min_size(
                egui::pos2(el.left(), el.top()),
                egui::vec2(w, el.height()),
            ));
        }
    }
    if el.right() > page.right() {
        let x0 = el.left().max(page.right());
        let w = (el.right() - x0).max(0.0);
        if w > 0.5 {
            v.push(egui::Rect::from_min_size(
                egui::pos2(x0, el.top()),
                egui::vec2(w, el.height()),
            ));
        }
    }
    if el.top() < page.top() {
        let y1 = el.bottom().min(page.top());
        let x0 = el.left().max(page.left());
        let x1 = el.right().min(page.right());
        if y1 - el.top() > 0.5 && x1 - x0 > 0.5 {
            v.push(egui::Rect::from_min_size(
                egui::pos2(x0, el.top()),
                egui::vec2(x1 - x0, y1 - el.top()),
            ));
        }
    }
    if el.bottom() > page.bottom() {
        let y0 = el.top().max(page.bottom());
        let x0 = el.left().max(page.left());
        let x1 = el.right().min(page.right());
        if el.bottom() - y0 > 0.5 && x1 - x0 > 0.5 {
            v.push(egui::Rect::from_min_size(
                egui::pos2(x0, y0),
                egui::vec2(x1 - x0, el.bottom() - y0),
            ));
        }
    }
    v
}

/// Apply a resize drag from handle `di` (0=NW,1=N,2=NE,3=E,4=SE,5=S,6=SW,7=W).
#[allow(clippy::too_many_arguments)]
fn apply_resize(
    el: &mut Element,
    di: usize,
    d: egui::Vec2,
    aspect: Option<f32>,
    lock_aspect: bool,
) {
    let mut nx = el.x;
    let mut ny = el.y;
    let mut nw = el.w;
    let mut nh = el.h;
    match di {
        0 => {
            nx += d.x;
            ny += d.y;
            nw -= d.x;
            nh -= d.y;
        }
        1 => {
            ny += d.y;
            nh -= d.y;
        }
        2 => {
            ny += d.y;
            nw += d.x;
            nh -= d.y;
        }
        3 => nw += d.x,
        4 => {
            nw += d.x;
            nh += d.y;
        }
        5 => nh += d.y,
        6 => {
            nx += d.x;
            nw -= d.x;
            nh += d.y;
        }
        7 => {
            nx += d.x;
            nw -= d.x;
        }
        _ => {}
    }
    if let Some(r) = aspect.filter(|_| !lock_aspect) {
        if di == 1 || di == 5 {
            nw = nh / r; // height-driven
        } else {
            nh = nw * r; // width-driven
        }
    }
    el.w = nw.clamp(56.0, PAGE_W);
    el.h = nh.clamp(38.0, PAGE_H);
    el.x = nx.clamp(-120.0, PAGE_W - 24.0);
    el.y = ny.clamp(-80.0, PAGE_H - 24.0);
}

/// Status-bar minimap: the page as a top-down block city.
fn draw_minimap(
    painter: &egui::Painter,
    rect: egui::Rect,
    els: &[(egui::Rect, egui::Color32, u8)],
    sel: Option<&egui::Rect>,
    view: Option<&egui::Rect>,
) {
    painter.rect_filled(rect, 3.0, L::INK);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0_f32, L::HAIRLINE),
    );
    let sc = (rect.width() / PAGE_W).min(rect.height() / PAGE_H);
    let mw = PAGE_W * sc;
    let mh = PAGE_H * sc;
    let org = rect.center() - egui::vec2(mw / 2.0, mh / 2.0);
    let page = egui::Rect::from_min_size(org, egui::vec2(mw, mh));
    painter.rect_filled(page, 1.0, egui::Color32::from_rgb(15, 24, 39));
    painter.rect_stroke(
        page,
        1.0,
        egui::Stroke::new(1.0_f32, L::HAIRLINE),
    );
    let m = |r: &egui::Rect| {
        egui::Rect::from_min_size(
            org + egui::vec2(r.min.x * sc, r.min.y * sc),
            egui::vec2((r.width() * sc).max(1.2), (r.height() * sc).max(1.2)),
        )
    };
    let clipped = painter.with_clip_rect(page);
    for (r, col, a) in els {
        clipped.rect_filled(
            m(r),
            0.5,
            egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), *a),
        );
    }
    if let Some(r) = sel {
        clipped.rect_stroke(
            m(r),
            0.5,
            egui::Stroke::new(1.2_f32, egui::Color32::WHITE),
        );
    }
    if let Some(v) = view {
        painter.rect_stroke(
            m(v),
            0.0,
            egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 145),
            ),
        );
    }
}

// -------------------------------------------------------------------- app

struct App {
    elements: Vec<Element>,
    selected: Option<u64>,
    next_id: u64,
    tex_counter: u64,
    spawn_count: u64,
    add_cycle: u64,

    zoom: f32,
    pan: egui::Vec2,
    view_init: bool,
    user_zoomed: bool,
    /// The avail rect the current fit was computed for (refit when it changes).
    fit_avail: egui::Rect,
    snap_enabled: bool,
    snap_size: f32,
    snap_fade: f32,

    undo_stack: Vec<Vec<Element>>,
    redo_stack: Vec<Vec<Element>>,
    pending_undo: Option<Vec<Element>>,
    doc_fp: u64,
    saved_fp: u64,
    doc_changed_at: Instant,
    cam_anim: Option<CamAnim>,
    text_focused: bool,
    text_edit_id: Option<egui::Id>,
    last_avail: egui::Rect,
    last_page_rect: egui::Rect,
    show_props: bool,

    mode: Mode,
    trans_p: f32,
    trans_from_pos: V3,
    trans_from_target: V3,
    snapshot: Option<CitySnapshot>,
    camera: Camera,

    last_instant: Instant,
    last_dt: f32,

    // chrome / canvas state
    tool: Tool,
    edit_mode: Option<u64>,
    hover_id: Option<u64>,
    hover_t: f32,
    sel_anim_id: Option<u64>,
    sel_anim_t: f32,
    drop_in: Option<f32>,
    resize_aspect: Option<f32>,

    // atmosphere / city life
    day_t: f32,
    day_auto: bool,
    city_clock: f32,
    cinema: bool,
    /// Building double-clicked in City View: select it on the page once back.
    pending_edit: Option<u64>,
    /// Start of the current arrow-key nudge burst (one undo entry per burst).
    nudge_at: Option<Instant>,
    /// Last window size, used to cancel the launch drop-in on resize.
    last_window_size: Option<egui::Vec2>,
    /// Commands from the embedded MCP server, executed on the GUI thread.
    mcp_rx: std::sync::mpsc::Receiver<mcp::Request>,
    /// Bound MCP endpoint, if the localhost server started.
    mcp_addr: Option<std::net::SocketAddr>,
    /// Inspector edits coalesce into one undo entry until the pointer is
    /// pressed/released or this idle timer expires.
    inspector_history_pending: Option<(Vec<Element>, Instant)>,
    /// Generation salt for element Area layers, bumped on whole-document swaps
    /// so layers are recreated in vector order.
    z_generation: u64,
    /// Multiple selected element ids (primary is always included when Some).
    multi_selection: Vec<u64>,
    /// Currently bound document path for open/save-as/autosave.
    save_path: std::path::PathBuf,
    /// Recently opened document paths.
    recent_files: Vec<std::path::PathBuf>,
    /// In-app open/save/import/export dialog.
    file_dialog: Option<FileDialog>,
    /// Last file/export error or status message shown briefly in the UI.
    status_notice: Option<(String, Instant)>,
    /// City View presentation mode (hides HUD clutter).
    presentation: bool,
    /// Unsaved changes confirmation when closing the window.
    show_close_confirm: bool,
    allow_close: bool,
    /// Optional asynchronous screenshot / export job.
    export_job: Option<ExportJob>,
    /// Pending MCP screenshot reply while waiting for a screenshot event.
    screenshot_reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
    /// Timestamp/tool name of the last MCP call, shown as an agent activity badge.
    agent_activity: Option<(String, Instant)>,
    agent_read_only: bool,
    agent_confirm_destructive: bool,
    /// Last non-empty text selection (element id, start char, end char).
    text_selection_range: Option<(u64, usize, usize)>,
    /// Element whose text editor should grab keyboard focus on this frame.
    edit_focus_pending: Option<u64>,
    /// Active City View GIF flythrough recording.
    city_recording: Option<CityRecording>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        install_theme(ctx);
        let mut next_id = 1u64;
        let mut tex_counter = 1u64;
        // Restore the autosaved document if one exists, else the sample
        // op-ed (which then drops onto the page with a stagger).
        let restored = persist::load_document(ctx);
        let drop_in = if restored.is_none() { Some(0.0f32) } else { None };
        let elements = restored
            .unwrap_or_else(|| sample::sample_document(ctx, &mut next_id, &mut tex_counter));
        if let Some(max_id) = elements.iter().map(|e| e.id).max() {
            next_id = next_id.max(max_id + 1);
        }
        let fp = persist::fingerprint(&elements);
        let (mcp_tx, mcp_rx) = std::sync::mpsc::channel();
        let mcp_addr = mcp::start_server(ctx.clone(), mcp_tx);
        Self {
            elements,
            selected: None,
            next_id,
            tex_counter,
            spawn_count: 0,
            add_cycle: 0,
            zoom: 0.7,
            pan: egui::Vec2::ZERO,
            view_init: false,
            user_zoomed: false,
            fit_avail: egui::Rect::NOTHING,
            snap_enabled: false,
            snap_size: 8.0,
            snap_fade: 0.0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_undo: None,
            doc_fp: fp,
            saved_fp: fp,
            doc_changed_at: Instant::now(),
            cam_anim: None,
            text_focused: false,
            text_edit_id: None,
            last_avail: egui::Rect::NOTHING,
            last_page_rect: egui::Rect::NOTHING,
            show_props: true,
            mode: Mode::Editor,
            trans_p: 0.0,
            trans_from_pos: CITY_POS,
            trans_from_target: CITY_TARGET,
            snapshot: None,
            camera: Camera::city_start(),
            last_instant: Instant::now(),
            last_dt: 0.016,
            tool: Tool::Select,
            edit_mode: None,
            hover_id: None,
            hover_t: 0.0,
            sel_anim_id: None,
            sel_anim_t: 0.0,
            drop_in,
            resize_aspect: None,
            day_t: 0.34,
            day_auto: true,
            city_clock: 0.0,
            cinema: false,
            pending_edit: None,
            nudge_at: None,
            last_window_size: None,
            mcp_rx,
            mcp_addr,
            inspector_history_pending: None,
            z_generation: 0,
            multi_selection: Vec::new(),
            save_path: std::path::PathBuf::from(persist::SAVE_PATH),
            recent_files: load_recent_files(),
            file_dialog: None,
            status_notice: None,
            presentation: false,
            show_close_confirm: false,
            allow_close: false,
            export_job: None,
            screenshot_reply: None,
            agent_activity: None,
            agent_read_only: false,
            agent_confirm_destructive: false,
            text_selection_range: None,
            edit_focus_pending: None,
            city_recording: None,
        }
    }

    // ------------------------------------------------------------- util

    fn commit_history(&mut self, pre: Vec<Element>) {
        self.undo_stack.push(pre);
        if self.undo_stack.len() > 60 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn push_history_now(&mut self) {
        let pre = self.elements.clone();
        self.commit_history(pre);
    }

    fn do_undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            let cur = std::mem::replace(&mut self.elements, prev);
            self.redo_stack.push(cur);
            self.z_generation = self.z_generation.wrapping_add(1);
            self.multi_selection
                .retain(|id| self.elements.iter().any(|e| e.id == *id));
            if let Some(sel) = self.selected {
                if !self.elements.iter().any(|e| e.id == sel) {
                    self.selected = None;
                }
            }
        }
    }

    fn do_redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            let cur = std::mem::replace(&mut self.elements, next);
            self.undo_stack.push(cur);
            self.z_generation = self.z_generation.wrapping_add(1);
            self.multi_selection
                .retain(|id| self.elements.iter().any(|e| e.id == *id));
            if let Some(sel) = self.selected {
                if !self.elements.iter().any(|e| e.id == sel) {
                    self.selected = None;
                }
            }
        }
    }

    fn element_layer_id(&self, id: u64) -> egui::LayerId {
        egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new(("wordman_element", self.z_generation, id)),
        )
    }

    fn bring_layer_to_front(&self, ctx: &egui::Context, id: u64) {
        ctx.move_to_top(self.element_layer_id(id));
    }

    fn send_layer_to_back(&self, ctx: &egui::Context, id: u64) {
        // egui only exposes move_to_top; promoting every other element in one
        // pass keeps their relative order and leaves the chosen layer at the
        // bottom of the Middle stack.
        for el in &self.elements {
            if el.id != id {
                ctx.move_to_top(self.element_layer_id(el.id));
            }
        }
    }

    fn flush_inspector_history_if_idle(&mut self, ctx: &egui::Context) {
        let should_flush = self
            .inspector_history_pending
            .as_ref()
            .map(|(_, at)| {
                at.elapsed().as_secs_f32() > 0.75
                    || ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released())
            })
            .unwrap_or(false);
        if should_flush {
            if let Some((pre, _)) = self.inspector_history_pending.take() {
                self.commit_history(pre);
            }
        }
    }

    fn flush_inspector_history_now(&mut self) {
        if let Some((pre, _)) = self.inspector_history_pending.take() {
            self.commit_history(pre);
        }
    }

    fn is_locked(&self, id: u64) -> bool {
        self.elements.iter().any(|e| e.id == id && e.locked)
    }

    fn sync_multi_selection(&mut self) {
        self.multi_selection
            .retain(|id| self.elements.iter().any(|e| e.id == *id));
        match self.selected {
            None => self.multi_selection.clear(),
            Some(id) => {
                if !self.multi_selection.contains(&id) {
                    self.multi_selection = vec![id];
                }
            }
        }
        if self.multi_selection.len() > 1 {
            self.multi_selection
                .retain(|id| self.elements.iter().any(|e| e.id == *id));
        }
        if let Some((id, _, _)) = self.text_selection_range {
            if self.selected != Some(id) && self.edit_mode != Some(id) {
                self.text_selection_range = None;
            }
        }
    }

    fn apply_multi_action(&mut self, action: MultiAct, ids: &[u64]) {
        let movable: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| self.elements.iter().any(|e| e.id == *id && !e.locked))
            .collect();
        if movable.len() < 2 {
            return;
        }
        let mut rects: Vec<(u64, f32, f32, f32, f32)> = movable
            .iter()
            .filter_map(|id| {
                self.elements
                    .iter()
                    .find(|e| e.id == *id)
                    .map(|e| (e.id, e.x, e.y, e.w, e.h))
            })
            .collect();
        match action {
            MultiAct::AlignLeft => {
                let v = rects.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
                for r in &mut rects {
                    r.1 = v;
                }
            }
            MultiAct::AlignHCenter => {
                let lo = rects.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
                let hi = rects
                    .iter()
                    .map(|r| r.1 + r.3)
                    .fold(f32::NEG_INFINITY, f32::max);
                let c = (lo + hi) / 2.0;
                for r in &mut rects {
                    r.1 = c - r.3 / 2.0;
                }
            }
            MultiAct::AlignRight => {
                let v = rects
                    .iter()
                    .map(|r| r.1 + r.3)
                    .fold(f32::NEG_INFINITY, f32::max);
                for r in &mut rects {
                    r.1 = v - r.3;
                }
            }
            MultiAct::AlignTop => {
                let v = rects.iter().map(|r| r.2).fold(f32::INFINITY, f32::min);
                for r in &mut rects {
                    r.2 = v;
                }
            }
            MultiAct::AlignVCenter => {
                let lo = rects.iter().map(|r| r.2).fold(f32::INFINITY, f32::min);
                let hi = rects
                    .iter()
                    .map(|r| r.2 + r.4)
                    .fold(f32::NEG_INFINITY, f32::max);
                let c = (lo + hi) / 2.0;
                for r in &mut rects {
                    r.2 = c - r.4 / 2.0;
                }
            }
            MultiAct::AlignBottom => {
                let v = rects
                    .iter()
                    .map(|r| r.2 + r.4)
                    .fold(f32::NEG_INFINITY, f32::max);
                for r in &mut rects {
                    r.2 = v - r.4;
                }
            }
            MultiAct::DistributeH => {
                rects.sort_by(|a, b| (a.1 + a.3 / 2.0).partial_cmp(&(b.1 + b.3 / 2.0)).unwrap_or(std::cmp::Ordering::Equal));
                if rects.len() >= 3 {
                    let first = rects[0].1 + rects[0].3 / 2.0;
                    let last = rects[rects.len() - 1].1 + rects[rects.len() - 1].3 / 2.0;
                    let step = (last - first) / (rects.len() - 1) as f32;
                    let len = rects.len();
                    for (i, r) in rects.iter_mut().enumerate().skip(1).take(len - 2) {
                        r.1 = first + step * i as f32 - r.3 / 2.0;
                    }
                }
            }
            MultiAct::DistributeV => {
                rects.sort_by(|a, b| (a.2 + a.4 / 2.0).partial_cmp(&(b.2 + b.4 / 2.0)).unwrap_or(std::cmp::Ordering::Equal));
                if rects.len() >= 3 {
                    let first = rects[0].2 + rects[0].4 / 2.0;
                    let last = rects[rects.len() - 1].2 + rects[rects.len() - 1].4 / 2.0;
                    let step = (last - first) / (rects.len() - 1) as f32;
                    let len = rects.len();
                    for (i, r) in rects.iter_mut().enumerate().skip(1).take(len - 2) {
                        r.2 = first + step * i as f32 - r.4 / 2.0;
                    }
                }
            }
            MultiAct::None => {}
        }
        for (id, x, y, _, _) in rects {
            if let Some(el) = self.elements.iter_mut().find(|e| e.id == id) {
                el.x = x.clamp(-120.0, PAGE_W - 24.0);
                el.y = y.clamp(-80.0, PAGE_H - 24.0);
            }
        }
    }

    fn duplicate_selected(&mut self) {
        let Some(id) = self.selected else { return };
        let Some(mut c) = self.elements.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        self.push_history_now();
        c.id = self.next_id;
        self.next_id += 1;
        c.x = (c.x + 26.0).clamp(-120.0, PAGE_W - 60.0);
        c.y = (c.y + 26.0).clamp(-80.0, PAGE_H - 60.0);
        let new_id = c.id;
        self.elements.push(c);
        self.selected = Some(new_id);
    }

    fn fit_page(&mut self) {
        if self.last_avail.width() > 1.0 {
            // keep clear of the ruler gutters
            let pad = L::chrome::RULER + 14.0;
            let aw = self.last_avail.width() - 2.0 * pad;
            let ah = self.last_avail.height() - 2.0 * pad;
            self.zoom = (aw / PAGE_W).min(ah / PAGE_H).clamp(0.15, 2.0);
            self.pan = egui::vec2(
                (self.last_avail.width() - PAGE_W * self.zoom) / 2.0,
                (self.last_avail.height() - PAGE_H * self.zoom) / 2.0,
            );
            self.fit_avail = self.last_avail;
        }
    }

    fn visible_page_center(&self) -> egui::Pos2 {
        if self.last_avail.width() > 1.0
            && self.last_page_rect.width() > 1.0
            && self.zoom > 0.001
        {
            let c = self.last_avail.center();
            egui::pos2(
                (c.x - self.last_page_rect.min.x) / self.zoom,
                (c.y - self.last_page_rect.min.y) / self.zoom,
            )
        } else {
            egui::pos2(PAGE_W / 2.0, PAGE_H / 2.0)
        }
    }

    fn spawn_offset(&mut self) -> egui::Vec2 {
        self.spawn_count += 1;
        let k = (self.spawn_count % 5) as f32;
        egui::vec2(k * 34.0 - 68.0, k * 26.0 - 52.0)
    }

    fn add_text_box(&mut self) {
        let c = self.visible_page_center() + self.spawn_offset();
        self.add_text_box_at(c);
    }

    fn add_text_box_at(&mut self, pos: egui::Pos2) {
        self.push_history_now();
        let id = self.next_id;
        self.next_id += 1;
        let x = (pos.x - 170.0).clamp(8.0, PAGE_W - 350.0);
        let y = (pos.y - 80.0).clamp(8.0, PAGE_H - 170.0);
        self.elements.push(Element::text_box(
            id,
            x,
            y,
            340.0,
            160.0,
            L::PAPER,
            L::INK_TEXT,
            "New text box — double-click to type, drag to move.",
            20.0,
            FontKind::Serif,
            false,
            false,
        ));
        self.selected = Some(id);
    }

    fn add_image_asset(&mut self, ctx: &egui::Context, idx: usize) {
        let c = self.visible_page_center() + self.spawn_offset();
        self.add_image_asset_at(ctx, idx, c);
    }

    fn add_image_asset_at(&mut self, ctx: &egui::Context, idx: usize, pos: egui::Pos2) {
        self.push_history_now();
        let asset = assets::builtin_asset(idx);
        let name = format!("{}-{}", asset.name, self.tex_counter);
        self.tex_counter += 1;
        let texture = ctx.load_texture(name, asset.image, egui::TextureOptions::LINEAR);
        let id = self.next_id;
        self.next_id += 1;
        let x = (pos.x - 190.0).clamp(8.0, PAGE_W - 390.0);
        let y = (pos.y - 130.0).clamp(8.0, PAGE_H - 270.0);
        self.elements.push(Element::image_box(
            id, x, y, 380.0, 254.0, asset.name, texture,
        ));
        self.selected = Some(id);
    }

    fn add_shape(&mut self, shape: ShapeKind) {
        self.push_history_now();
        let (w, h, bg, fg, label): (f32, f32, egui::Color32, egui::Color32, &str) = match shape {
            ShapeKind::Star => (200.0, 140.0, L::RED, egui::Color32::WHITE, "WOW!"),
            ShapeKind::Circle => (150.0, 150.0, L::TEAL_DARK, egui::Color32::WHITE, ""),
            ShapeKind::Arrow => (190.0, 84.0, L::AMBER, L::INK, ""),
            ShapeKind::Rect => (230.0, 140.0, L::PAPER, L::INK_TEXT, "New shape"),
        };
        let c = self.visible_page_center() + self.spawn_offset();
        let id = self.next_id;
        self.next_id += 1;
        let x = (c.x - w / 2.0).clamp(8.0, (PAGE_W - w - 8.0).max(8.0));
        let y = (c.y - h / 2.0).clamp(8.0, (PAGE_H - h - 8.0).max(8.0));
        self.elements
            .push(Element::shape_box(id, x, y, w, h, bg, fg, shape, label));
        self.selected = Some(id);
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<egui::DroppedFile> = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            self.push_history_now();
        }
        for file in dropped {
            let bytes: Option<Vec<u8>> = if let Some(b) = &file.bytes {
                Some(b.to_vec())
            } else if let Some(p) = &file.path {
                std::fs::read(p).ok()
            } else {
                None
            };
            let Some(bytes) = bytes else { continue };
            let Some(mut img) = assets::decode_image(&bytes) else {
                continue;
            };
            let (iw, ih) = (img.size[0].max(1) as f32, img.size[1].max(1) as f32);
            let name = file
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "dropped_image.png".to_string());
            let tex_name = format!("{}-{}", name, self.tex_counter);
            self.tex_counter += 1;
            let texture = ctx.load_texture(
                tex_name,
                std::mem::take(&mut img),
                egui::TextureOptions::LINEAR,
            );
            let w = 380.0f32;
            let h = (w * ih / iw).clamp(60.0, 480.0);
            let c = self.visible_page_center() + self.spawn_offset();
            let id = self.next_id;
            self.next_id += 1;
            self.elements.push(Element::image_box_with_bytes(
                id,
                (c.x - w / 2.0).clamp(8.0, PAGE_W - w - 8.0),
                (c.y - h / 2.0).clamp(8.0, PAGE_H - h - 8.0),
                w,
                h,
                name,
                texture,
                Some(std::sync::Arc::from(bytes.into_boxed_slice())),
            ));
            self.selected = Some(id);
        }
    }

    fn delete_selected(&mut self) {
        let mut ids = self.multi_selection.clone();
        if let Some(id) = self.selected {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.retain(|id| !self.is_locked(*id));
        if ids.is_empty() {
            return;
        }
        self.push_history_now();
        self.elements.retain(|e| !ids.contains(&e.id));
        self.selected = None;
        self.multi_selection.clear();
        self.edit_mode = None;
    }

    fn enter_city(&mut self, ctx: &egui::Context) {
        self.snapshot = Some(CitySnapshot::build(ctx, &self.elements));
        self.drop_in = None;
        self.trans_from_pos = CITY_POS;
        self.trans_from_target = CITY_TARGET;
        self.trans_p = 0.0;
        self.pending_edit = None;
        self.mode = Mode::Entering;
    }

    fn start_leaving(&mut self) {
        self.cam_anim = None;
        self.trans_from_pos = self.camera.pos;
        self.trans_from_target = self.camera.target_at(14.0);
        self.mode = Mode::Leaving;
    }

    // ---------------------------------------------------------- inspector

    fn inspector(&mut self, ctx: &egui::Context) {
        self.text_focused = false;
        if !self.show_props {
            return;
        }
        // Snapshot for undo: committed after the panel if anything changed.
        let pre_fp = persist::fingerprint(&self.elements);
        let pre_doc = self.elements.clone();
        let mut hide = false;

        egui::SidePanel::right("wordman_inspector")
            .resizable(true)
            .default_width(L::chrome::INSPECTOR_W)
            .min_width(244.0)
            .frame(
                egui::Frame::none()
                    .fill(L::PANEL)
                    .inner_margin(egui::Margin::symmetric(L::space::MD, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("INSPECTOR")
                            .font(font_bold(11.5))
                            .color(L::TEAL),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bevel_button(ui, "Hide", 44.0, false)
                            .on_hover_text("Collapse the inspector")
                            .clicked()
                        {
                            hide = true;
                        }
                    });
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let sel_idx = self
                            .selected
                            .and_then(|id| self.elements.iter().position(|e| e.id == id));
                        match sel_idx {
                            None => {
                                ui.add_space(L::space::SM);
                                ui.label(
                                    egui::RichText::new("NO SELECTION")
                                        .font(font_bold(13.0))
                                        .color(L::PAPER),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Click an element on the page to inspect its geometry and style.",
                                    )
                                    .font(font_ui(11.0))
                                    .color(L::MUTED),
                                );
                                ui.add_space(L::space::XS);
                                let total_chars: usize =
                                    self.elements.iter().map(|e| e.char_count()).sum();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} elements  ·  {} characters",
                                        self.elements.len(),
                                        total_chars
                                    ))
                                    .font(font_mono(10.5))
                                    .color(L::MUTED),
                                );
                                if let Some(t) = self.elements.iter().max_by(|a, b| {
                                    a.city_height()
                                        .partial_cmp(&b.city_height())
                                        .unwrap()
                                }) {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Tallest tower: “{}” · {:.0} m",
                                            t.label(),
                                            t.city_height()
                                        ))
                                        .font(font_ui(10.5))
                                        .color(L::MUTED),
                                    );
                                }
                                ui.separator();
                                inspector_heading(ui, "CITY VIEW");
                                ui.label(
                                    egui::RichText::new(
                                        "Every element becomes a building at its page position. \
                                         The city lives a full day-night cycle; click a building to \
                                         fly to it, double-click it to come back and edit it.",
                                    )
                                    .font(font_ui(11.0))
                                    .color(L::MUTED),
                                );
                                ui.separator();
                                inspector_heading(ui, "SHORTCUTS");
                                for (key, what) in [
                                    ("V / T / I / H", "select · text · image · hand"),
                                    ("Space / MMB", "pan the page"),
                                    ("Ctrl+wheel", "zoom toward cursor"),
                                    ("Arrows", "nudge 1 px · Shift = 10 px"),
                                    ("Ctrl+Z / Y", "undo · redo · Ctrl+D duplicates"),
                                    ("Double-click", "edit text · F fit · Del delete"),
                                    ("Alt+drag", "bypass snapping & guides"),
                                    ("Esc", "enter / leave City View"),
                                ] {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(key)
                                                .font(font_mono(10.0))
                                                .color(L::TEAL),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!("— {what}"))
                                                .font(font_ui(10.5))
                                                .color(L::MUTED),
                                        );
                                    });
                                }
                                if let Some(addr) = self.mcp_addr {
                                    ui.separator();
                                    inspector_heading(ui, "AGENT CONTROL");
                                    ui.label(
                                        egui::RichText::new("MCP server (Streamable HTTP)")
                                            .font(font_ui(11.0))
                                            .color(L::MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("http://{addr}/mcp"))
                                            .font(font_mono(9.5))
                                            .color(L::TEAL),
                                    );
                                    if bevel_button(
                                        ui,
                                        if self.agent_read_only {
                                            "Agent read-only: ON"
                                        } else {
                                            "Agent read-only: OFF"
                                        },
                                        0.0,
                                        self.agent_read_only,
                                    )
                                    .on_hover_text(
                                        "Block all mutating MCP calls (screenshot/export/read stay allowed)",
                                    )
                                    .clicked()
                                    {
                                        self.agent_read_only = !self.agent_read_only;
                                    }
                                    if bevel_button(
                                        ui,
                                        if self.agent_confirm_destructive {
                                            "Confirm destructive: ON"
                                        } else {
                                            "Confirm destructive: OFF"
                                        },
                                        0.0,
                                        self.agent_confirm_destructive,
                                    )
                                    .on_hover_text(
                                        "Destructive MCP tools require {\"confirm\": true}",
                                    )
                                    .clicked()
                                    {
                                        self.agent_confirm_destructive =
                                            !self.agent_confirm_destructive;
                                    }
                                }
                            }
                            Some(idx) => {
                                let el_id = self.elements[idx].id;
                                let mut act = PropAct::None;
                                let mut duplicate: Option<Element> = None;
                                let mut fit_height = false;
                                let multi_ids = self.multi_selection.clone();
                                let mut multi_act = MultiAct::None;
                                let mut replace_image_for: Option<u64> = None;
                                let inline_sel = self
                                    .text_selection_range
                                    .and_then(|(id, s, e)| if id == el_id { Some((s, e)) } else { None });
                                {
                                    let el = &mut self.elements[idx];
                                    ui.add_space(L::space::XS);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("#{}", el_id))
                                                .font(font_mono(10.5))
                                                .color(L::TEAL),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(el.label())
                                                    .font(font_bold(12.5))
                                                    .color(L::PAPER),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    if multi_ids.len() > 1 {
                                        ui.add_space(L::space::XS);
                                        inspector_heading(
                                            ui,
                                            &format!("MULTI-SELECTION ({})", multi_ids.len()),
                                        );
                                        ui.label(
                                            egui::RichText::new(
                                                "Shift-click elements to add or remove them. Locked elements stay put.",
                                            )
                                            .font(font_ui(10.5))
                                            .color(L::MUTED),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for (value, label, hint) in [
                                                (MultiAct::AlignLeft, "L", "Align left edges"),
                                                (MultiAct::AlignHCenter, "HC", "Align horizontal centers"),
                                                (MultiAct::AlignRight, "R", "Align right edges"),
                                                (MultiAct::AlignTop, "T", "Align top edges"),
                                                (MultiAct::AlignVCenter, "VC", "Align vertical centers"),
                                                (MultiAct::AlignBottom, "B", "Align bottom edges"),
                                                (MultiAct::DistributeH, "Dist H", "Distribute horizontally"),
                                                (MultiAct::DistributeV, "Dist V", "Distribute vertically"),
                                            ] {
                                                if bevel_button(ui, label, 42.0, false)
                                                    .on_hover_text(hint)
                                                    .clicked()
                                                {
                                                    multi_act = value;
                                                }
                                            }
                                        });
                                    }
                                    ui.separator();

                                    inspector_heading(ui, "TRANSFORM");
                                    egui::Grid::new("pos_grid")
                                        .num_columns(4)
                                        .spacing(egui::vec2(6.0, 6.0))
                                        .show(ui, |ui| {
                                            let field = |ui: &mut egui::Ui,
                                                         value: &mut f32,
                                                         lo: f32,
                                                         hi: f32| {
                                                ui.add(
                                                    egui::DragValue::new(value)
                                                        .range(lo..=hi)
                                                        .speed(1.0)
                                                        .max_decimals(1)
                                                        .suffix(" px"),
                                                );
                                            };
                                            ui.label(
                                                egui::RichText::new("X")
                                                    .font(font_mono(10.0))
                                                    .color(L::MUTED),
                                            );
                                            field(ui, &mut el.x, -120.0, PAGE_W);
                                            ui.label(
                                                egui::RichText::new("Y")
                                                    .font(font_mono(10.0))
                                                    .color(L::MUTED),
                                            );
                                            field(ui, &mut el.y, -80.0, PAGE_H);
                                            ui.end_row();
                                            ui.label(
                                                egui::RichText::new("W")
                                                    .font(font_mono(10.0))
                                                    .color(L::MUTED),
                                            );
                                            field(ui, &mut el.w, 56.0, PAGE_W);
                                            ui.label(
                                                egui::RichText::new("H")
                                                    .font(font_mono(10.0))
                                                    .color(L::MUTED),
                                            );
                                            field(ui, &mut el.h, 38.0, PAGE_H);
                                            ui.end_row();
                                        });

                                    ui.add_space(L::space::XS);
                                    ui.horizontal(|ui| {
                                        if bevel_button(ui, "Front", 54.0, false)
                                            .on_hover_text("Bring to front")
                                            .clicked()
                                        {
                                            act = PropAct::BringFront;
                                        }
                                        if bevel_button(ui, "Back", 54.0, false)
                                            .on_hover_text("Send to back")
                                            .clicked()
                                        {
                                            act = PropAct::SendBack;
                                        }
                                        if bevel_button(ui, "Center", 62.0, false)
                                            .on_hover_text("Center on the page")
                                            .clicked()
                                        {
                                            act = PropAct::CenterPage;
                                        }
                                    });

                                    let tower_h = el.city_height();
                                    match &mut el.kind {
                                        ElementKind::Text {
                                            text,
                                            font_size,
                                            font_kind,
                                            bold,
                                            italic,
                                            fg,
                                            align,
                                            underline,
                                            drop_cap,
                                            line_height,
                                            letter_spacing,
                                            runs,
                                        } => {
                                            ui.separator();
                                            inspector_heading(ui, "TYPOGRAPHY");
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} chars · {:.1} m tower",
                                                    text.chars().count(),
                                                    tower_h
                                                ))
                                                .font(font_mono(10.0))
                                                .color(L::MUTED),
                                            );
                                            ui.add(
                                                egui::Slider::new(font_size, 8.0..=110.0)
                                                    .text("size"),
                                            );
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Line")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(line_height)
                                                        .range(0.0..=3.0)
                                                        .speed(0.02)
                                                        .max_decimals(2)
                                                        .suffix(" ×"),
                                                )
                                                .on_hover_text("Line-height multiplier (0 = automatic editorial leading)");
                                                ui.label(
                                                    egui::RichText::new("Track")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(letter_spacing)
                                                        .range(-1.0..=12.0)
                                                        .speed(0.1)
                                                        .max_decimals(1)
                                                        .suffix(" px"),
                                                )
                                                .on_hover_text("Extra letter spacing in page pixels");
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Font")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                let mut kind = *font_kind;
                                                egui::ComboBox::from_id_salt("font_kind")
                                                    .selected_text(kind.label())
                                                    .width(116.0)
                                                    .show_ui(ui, |ui| {
                                                        ui.selectable_value(
                                                            &mut kind,
                                                            FontKind::Sans,
                                                            "Sans",
                                                        );
                                                        ui.selectable_value(
                                                            &mut kind,
                                                            FontKind::Serif,
                                                            "Serif",
                                                        );
                                                        ui.selectable_value(
                                                            &mut kind,
                                                            FontKind::Mono,
                                                            "Mono",
                                                        );
                                                    });
                                                *font_kind = kind;
                                            });
                                            ui.label(
                                                egui::RichText::new("Align")
                                                    .font(font_ui(11.0))
                                                    .color(L::MUTED),
                                            );
                                            ui.horizontal(|ui| {
                                                for (value, label) in
                                                    [(0u8, "Left"), (1, "Center"), (2, "Right")]
                                                {
                                                    if bevel_button(
                                                        ui,
                                                        label,
                                                        58.0,
                                                        *align == value,
                                                    )
                                                    .clicked()
                                                    {
                                                        *align = value;
                                                    }
                                                }
                                            });
                                            ui.label(
                                                egui::RichText::new("Style")
                                                    .font(font_ui(11.0))
                                                    .color(L::MUTED),
                                            );
                                            ui.horizontal(|ui| {
                                                if bevel_button(ui, "Bold", 54.0, *bold)
                                                    .on_hover_text("Bold")
                                                    .clicked()
                                                {
                                                    *bold = !*bold;
                                                }
                                                if bevel_button(ui, "Italic", 54.0, *italic)
                                                    .on_hover_text("Italic")
                                                    .clicked()
                                                {
                                                    *italic = !*italic;
                                                }
                                                if bevel_button(ui, "Under", 58.0, *underline)
                                                    .on_hover_text("Underline")
                                                    .clicked()
                                                {
                                                    *underline = !*underline;
                                                }
                                            });
                                            ui.checkbox(drop_cap, "Drop cap (first letter)");
                                            let char_count = text.chars().count();
                                            if let Some((s, e)) = inline_sel.filter(|(s, e)| {
                                                s < e && *e <= char_count
                                            }) {
                                                inspector_heading(
                                                    ui,
                                                    &format!("INLINE SELECTION · CHARS {s}–{e}"),
                                                );
                                                let probe = s.min(char_count.saturating_sub(1));
                                                let run = text_run_at(runs, probe);
                                                let cur_bold = run.and_then(|r| r.bold).unwrap_or(*bold);
                                                let cur_italic =
                                                    run.and_then(|r| r.italic).unwrap_or(*italic);
                                                let cur_underline =
                                                    run.and_then(|r| r.underline).unwrap_or(*underline);
                                                let cur_fg = run.and_then(|r| r.fg).unwrap_or(*fg);
                                                ui.horizontal(|ui| {
                                                    if bevel_button(ui, "Bold", 50.0, cur_bold)
                                                        .clicked()
                                                    {
                                                        apply_text_run_patch(
                                                            runs,
                                                            s,
                                                            e,
                                                            &TextRunPatch {
                                                                bold: Some(!cur_bold),
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                    if bevel_button(ui, "Italic", 50.0, cur_italic)
                                                        .clicked()
                                                    {
                                                        apply_text_run_patch(
                                                            runs,
                                                            s,
                                                            e,
                                                            &TextRunPatch {
                                                                italic: Some(!cur_italic),
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                    if bevel_button(ui, "Under", 52.0, cur_underline)
                                                        .clicked()
                                                    {
                                                        apply_text_run_patch(
                                                            runs,
                                                            s,
                                                            e,
                                                            &TextRunPatch {
                                                                underline: Some(!cur_underline),
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                });
                                                ui.horizontal(|ui| {
                                                    for c in [
                                                        L::INK_TEXT,
                                                        egui::Color32::WHITE,
                                                        L::RED,
                                                        L::TEAL,
                                                        L::AMBER,
                                                    ] {
                                                        if swatch_button(ui, c, cur_fg == c)
                                                            .clicked()
                                                        {
                                                            apply_text_run_patch(
                                                                runs,
                                                                s,
                                                                e,
                                                                &TextRunPatch {
                                                                    fg: Some(c),
                                                                    ..Default::default()
                                                                },
                                                            );
                                                        }
                                                    }
                                                    let mut picked = cur_fg;
                                                    if ui.color_edit_button_srgba(&mut picked).changed()
                                                    {
                                                        apply_text_run_patch(
                                                            runs,
                                                            s,
                                                            e,
                                                            &TextRunPatch {
                                                                fg: Some(picked),
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                });
                                                ui.horizontal(|ui| {
                                                    if bevel_button(ui, "Clear inline", 0.0, false)
                                                        .on_hover_text(
                                                            "Remove inline overrides in this selected range",
                                                        )
                                                        .clicked()
                                                    {
                                                        clear_text_run_range(runs, s, e);
                                                    }
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} runs",
                                                            runs.len()
                                                        ))
                                                        .font(font_mono(9.5))
                                                        .color(L::MUTED),
                                                    );
                                                });
                                                ui.label(
                                                    egui::RichText::new(
                                                        "Select text in the page editor to target a range; click Clear inline to reset it.",
                                                    )
                                                    .font(font_ui(10.0))
                                                    .color(L::DIM),
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new("Text colour")
                                                    .font(font_ui(11.0))
                                                    .color(L::MUTED),
                                            );
                                            ui.horizontal(|ui| {
                                                for c in [
                                                    L::INK_TEXT,
                                                    egui::Color32::WHITE,
                                                    L::RED,
                                                    L::TEAL,
                                                    L::AMBER,
                                                ] {
                                                    if swatch_button(ui, c, *fg == c).clicked() {
                                                        *fg = c;
                                                    }
                                                }
                                                ui.color_edit_button_srgba(fg);
                                            });
                                            if bevel_button(ui, "Fit height to text", 0.0, false)
                                                .on_hover_text(
                                                    "Resize only this box's height to fit its text once",
                                                )
                                                .clicked()
                                            {
                                                fit_height = true;
                                            }
                                        }
                                        ElementKind::Image {
                                            asset_name,
                                            frame,
                                            fit,
                                            crop,
                                            ..
                                        } => {
                                            ui.separator();
                                            inspector_heading(ui, "IMAGE");
                                            ui.label(
                                                egui::RichText::new(asset_name.as_str())
                                                    .font(font_mono(10.5))
                                                    .color(L::MUTED),
                                            );
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Fit")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                egui::ComboBox::from_id_salt("image_fit")
                                                    .selected_text(fit.label())
                                                    .width(116.0)
                                                    .show_ui(ui, |ui| {
                                                        for option in ImageFit::ALL {
                                                            ui.selectable_value(
                                                                fit,
                                                                option,
                                                                option.label(),
                                                            );
                                                        }
                                                    });
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Frame")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                egui::ComboBox::from_id_salt("image_frame")
                                                    .selected_text(frame.label())
                                                    .width(116.0)
                                                    .show_ui(ui, |ui| {
                                                        for option in ImageFrame::ALL {
                                                            ui.selectable_value(
                                                                frame,
                                                                option,
                                                                option.label(),
                                                            );
                                                        }
                                                    });
                                            });
                                            let [u0, v0, u1, v1] = sanitize_image_crop(*crop);
                                            let mut left = u0 * 100.0;
                                            let mut right = (1.0 - u1) * 100.0;
                                            let mut top = v0 * 100.0;
                                            let mut bottom = (1.0 - v1) * 100.0;
                                            let before = (left, top, right, bottom);
                                            inspector_heading(ui, "CROP (%)");
                                            egui::Grid::new("image_crop_grid")
                                                .num_columns(4)
                                                .spacing(egui::vec2(6.0, 4.0))
                                                .show(ui, |ui| {
                                                    ui.label(egui::RichText::new("L").font(font_mono(10.0)).color(L::MUTED));
                                                    ui.add(egui::DragValue::new(&mut left).range(0.0..=90.0).max_decimals(1).suffix("%"));
                                                    ui.label(egui::RichText::new("R").font(font_mono(10.0)).color(L::MUTED));
                                                    ui.add(egui::DragValue::new(&mut right).range(0.0..=90.0).max_decimals(1).suffix("%"));
                                                    ui.end_row();
                                                    ui.label(egui::RichText::new("T").font(font_mono(10.0)).color(L::MUTED));
                                                    ui.add(egui::DragValue::new(&mut top).range(0.0..=90.0).max_decimals(1).suffix("%"));
                                                    ui.label(egui::RichText::new("B").font(font_mono(10.0)).color(L::MUTED));
                                                    ui.add(egui::DragValue::new(&mut bottom).range(0.0..=90.0).max_decimals(1).suffix("%"));
                                                    ui.end_row();
                                                });
                                            if (left, top, right, bottom) != before {
                                                if left + right > 90.0 {
                                                    let k = 90.0 / (left + right);
                                                    left *= k;
                                                    right *= k;
                                                }
                                                if top + bottom > 90.0 {
                                                    let k = 90.0 / (top + bottom);
                                                    top *= k;
                                                    bottom *= k;
                                                }
                                                *crop = if left < 0.05
                                                    && right < 0.05
                                                    && top < 0.05
                                                    && bottom < 0.05
                                                {
                                                    None
                                                } else {
                                                    Some([
                                                        left / 100.0,
                                                        top / 100.0,
                                                        1.0 - right / 100.0,
                                                        1.0 - bottom / 100.0,
                                                    ])
                                                };
                                            }
                                            if bevel_button(ui, "Reset crop", 0.0, false).clicked() {
                                                *crop = None;
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Tower facade · {:.1} m in City View",
                                                    tower_h
                                                ))
                                                .font(font_ui(10.5))
                                                .color(L::DIM),
                                            );
                                            ui.label(
                                                egui::RichText::new(
                                                    "Resize keeps aspect; hold Shift to free it. Crop insets apply to every frame and fit mode.",
                                                )
                                                .font(font_ui(10.5))
                                                .color(L::DIM),
                                            );
                                            if bevel_button(ui, "Replace image…", 0.0, false)
                                                .on_hover_text("Replace this picture from a PNG/JPG file")
                                                .clicked()
                                            {
                                                replace_image_for = Some(el_id);
                                            }
                                        }
                                        ElementKind::Shape { shape, label, fg } => {
                                            ui.separator();
                                            inspector_heading(ui, "SHAPE");
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Kind")
                                                        .font(font_ui(11.0))
                                                        .color(L::MUTED),
                                                );
                                                let mut sk = *shape;
                                                egui::ComboBox::from_id_salt("shape_kind")
                                                    .selected_text(sk.label())
                                                    .width(116.0)
                                                    .show_ui(ui, |ui| {
                                                        for option in ShapeKind::ALL {
                                                            ui.selectable_value(
                                                                &mut sk,
                                                                option,
                                                                option.label(),
                                                            );
                                                        }
                                                    });
                                                *shape = sk;
                                            });
                                            ui.label(
                                                egui::RichText::new("Label")
                                                    .font(font_ui(11.0))
                                                    .color(L::MUTED),
                                            );
                                            let lresp = ui.add(
                                                egui::TextEdit::singleline(label)
                                                    .desired_width(220.0),
                                            );
                                            if lresp.has_focus() {
                                                self.text_focused = true;
                                                self.text_edit_id = Some(lresp.id);
                                            }
                                            ui.label(
                                                egui::RichText::new("Label colour")
                                                    .font(font_ui(11.0))
                                                    .color(L::MUTED),
                                            );
                                            ui.horizontal(|ui| {
                                                for c in [
                                                    egui::Color32::WHITE,
                                                    L::INK_TEXT,
                                                    L::AMBER,
                                                ] {
                                                    if swatch_button(ui, c, *fg == c).clicked() {
                                                        *fg = c;
                                                    }
                                                }
                                                ui.color_edit_button_srgba(fg);
                                            });
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Sticker plinth · {:.1} m in City View",
                                                    tower_h
                                                ))
                                                .font(font_ui(10.5))
                                                .color(L::DIM),
                                            );
                                        }
                                    }

                                    if fit_height {
                                        if let ElementKind::Text {
                                            text,
                                            font_size,
                                            font_kind,
                                            bold,
                                            italic,
                                            fg,
                                            align,
                                            underline,
                                            drop_cap,
                                            line_height,
                                            letter_spacing,
                                            runs,
                                        } = &el.kind
                                        {
                                            let job = text_job_runs(
                                                text,
                                                runs,
                                                *font_size,
                                                *font_kind,
                                                *bold,
                                                *italic,
                                                *underline,
                                                *fg,
                                                *align,
                                                *drop_cap,
                                                *line_height,
                                                *letter_spacing,
                                                el.w - 2.0 * L::typo::TEXT_PAD,
                                                1.0,
                                            );
                                            let galley = ctx.fonts(|f| f.layout_job(job));
                                            el.h = (galley.rect.height()
                                                + 2.0 * L::typo::TEXT_PAD
                                                + 4.0)
                                                .clamp(38.0, PAGE_H);
                                        }
                                    }

                                    ui.separator();
                                    inspector_heading(ui, "FILL");
                                    ui.horizontal(|ui| {
                                        for c in [
                                            L::PAPER,
                                            L::INK,
                                            L::RED,
                                            L::TEAL_DARK,
                                            L::AMBER,
                                            egui::Color32::from_rgb(30, 34, 48),
                                        ] {
                                            if swatch_button(ui, c, el.bg == c).clicked() {
                                                el.bg = c;
                                            }
                                        }
                                        ui.color_edit_button_srgba(&mut el.bg);
                                    });

                                    ui.separator();
                                    ui.horizontal(|ui| {
                                        let lock_label = if el.locked { "Locked" } else { "Unlocked" };
                                        if bevel_button(ui, lock_label, 94.0, el.locked)
                                            .on_hover_text("Lock / unlock canvas edits")
                                            .clicked()
                                        {
                                            el.locked = !el.locked;
                                        }
                                        if bevel_button(ui, "Duplicate", 82.0, false)
                                            .on_hover_text("Duplicate (Ctrl+D)")
                                            .clicked()
                                        {
                                            act = PropAct::Duplicate;
                                            duplicate = Some(el.clone());
                                        }
                                    });
                                    ui.add_space(L::space::XS);
                                    let full_w = ui.available_width();
                                    let delete_label = if multi_ids.len() > 1 {
                                        format!("Delete {} elements", multi_ids.len())
                                    } else {
                                        "Delete element".to_string()
                                    };
                                    if danger_button(ui, &delete_label, full_w)
                                        .on_hover_text("Delete selected element(s) (Del)")
                                        .clicked()
                                    {
                                        act = PropAct::Delete;
                                    }
                                }
                                match act {
                                    PropAct::Delete => {
                                        self.delete_selected();
                                    }
                                    PropAct::Duplicate => {
                                        if let Some(mut c) = duplicate {
                                            c.id = self.next_id;
                                            self.next_id += 1;
                                            c.x = (c.x + 26.0).clamp(-120.0, PAGE_W - 60.0);
                                            c.y = (c.y + 26.0).clamp(-80.0, PAGE_H - 60.0);
                                            let new_id = c.id;
                                            self.elements.push(c);
                                            self.selected = Some(new_id);
                                        }
                                    }
                                    PropAct::BringFront => {
                                        if let Some(pos) =
                                            self.elements.iter().position(|e| e.id == el_id)
                                        {
                                            let el = self.elements.remove(pos);
                                            self.elements.push(el);
                                            self.bring_layer_to_front(ctx, el_id);
                                        }
                                    }
                                    PropAct::SendBack => {
                                        if let Some(pos) =
                                            self.elements.iter().position(|e| e.id == el_id)
                                        {
                                            let el = self.elements.remove(pos);
                                            self.elements.insert(0, el);
                                            self.send_layer_to_back(ctx, el_id);
                                        }
                                    }
                                    PropAct::CenterPage => {
                                        if let Some(el) = self
                                            .elements
                                            .iter_mut()
                                            .find(|e| e.id == el_id)
                                        {
                                            el.x = ((PAGE_W - el.w) / 2.0)
                                                .clamp(-120.0, PAGE_W - 24.0);
                                            el.y = ((PAGE_H - el.h) / 2.0)
                                                .clamp(-80.0, PAGE_H - 24.0);
                                        }
                                    }
                                    PropAct::None => {}
                                }
                                if multi_act != MultiAct::None {
                                    self.apply_multi_action(multi_act, &multi_ids);
                                }
                                if let Some(id) = replace_image_for {
                                    self.open_file_dialog(FileDialogMode::ReplaceImage(id));
                                }
                            }
                        }
                    });
            });
        if hide {
            self.show_props = false;
        }
        if persist::fingerprint(&self.elements) != pre_fp {
            if let Some((_, at)) = &mut self.inspector_history_pending {
                *at = Instant::now();
            } else {
                self.inspector_history_pending = Some((pre_doc, Instant::now()));
            }
        }
    }

    // ------------------------------------------------------------- rulers

    fn draw_rulers(
        &self,
        painter: &egui::Painter,
        avail: egui::Rect,
        page_rect: egui::Rect,
        zoom: f32,
    ) {
        let rh = L::chrome::RULER;
        let top_full = egui::Rect::from_min_size(avail.min, egui::vec2(avail.width(), rh));
        let left_full = egui::Rect::from_min_size(avail.min, egui::vec2(rh, avail.height()));
        // Rulers live in their own gutters and are clipped away wherever the
        // page is panned underneath them, so they never cover page content.
        let top_clip_h = (page_rect.top() - top_full.top()).clamp(0.0, rh);
        let left_clip_w = (page_rect.left() - left_full.left()).clamp(0.0, rh);
        let top = egui::Rect::from_min_size(top_full.min, egui::vec2(avail.width(), top_clip_h));
        let left =
            egui::Rect::from_min_size(left_full.min, egui::vec2(left_clip_w, avail.height()));
        if top.height() > 0.5 {
            painter.rect_filled(top, 0.0, L::PANEL);
            painter.line_segment(
                [top.left_bottom(), top.right_bottom()],
                egui::Stroke::new(1.0_f32, L::HAIRLINE),
            );
        }
        if left.width() > 0.5 {
            painter.rect_filled(left, 0.0, L::PANEL);
            painter.line_segment(
                [left.right_top(), left.right_bottom()],
                egui::Stroke::new(1.0_f32, L::HAIRLINE),
            );
        }
        let mono = font_mono(8.5);
        if top.height() > 6.0 {
            let tp = painter.with_clip_rect(top);
            let min_doc = (top.left() - page_rect.left()) / zoom;
            let max_doc = (top.right() - page_rect.left()) / zoom;
            let mut tick = ((min_doc / 50.0).floor() as i32) * 50;
            let end_tick = ((max_doc / 50.0).ceil() as i32) * 50;
            while tick <= end_tick {
                let sx = page_rect.left() + tick as f32 * zoom;
                let major = tick.rem_euclid(200) == 0;
                let medium = tick.rem_euclid(100) == 0;
                let len: f32 = if major {
                    9.0
                } else if medium {
                    6.0
                } else {
                    3.0
                };
                tp.line_segment(
                    [
                        egui::pos2(sx, top.bottom() - len.min(top.height())),
                        egui::pos2(sx, top.bottom()),
                    ],
                    egui::Stroke::new(
                        1.0_f32,
                        if major { L::MUTED } else if medium { L::DIM } else { L::HAIRLINE },
                    ),
                );
                if major && sx > top.left() + 14.0 && sx < top.right() - 8.0 {
                    tp.text(
                        egui::pos2(sx + 2.5, top.top() + top.height() * 0.5),
                        egui::Align2::LEFT_CENTER,
                        &format!("{tick}"),
                        mono.clone(),
                        L::MUTED,
                    );
                }
                tick += 50;
            }
        }
        if left.width() > 6.0 {
            let lp = painter.with_clip_rect(left);
            let min_doc = (left.top() - page_rect.top()) / zoom;
            let max_doc = (left.bottom() - page_rect.top()) / zoom;
            let mut tick = ((min_doc / 50.0).floor() as i32) * 50;
            let end_tick = ((max_doc / 50.0).ceil() as i32) * 50;
            while tick <= end_tick {
                let sy = page_rect.top() + tick as f32 * zoom;
                let major = tick.rem_euclid(200) == 0;
                let medium = tick.rem_euclid(100) == 0;
                let len: f32 = if major {
                    9.0
                } else if medium {
                    6.0
                } else {
                    3.0
                };
                lp.line_segment(
                    [
                        egui::pos2(left.right() - len.min(left.width()), sy),
                        egui::pos2(left.right(), sy),
                    ],
                    egui::Stroke::new(
                        1.0_f32,
                        if major { L::MUTED } else if medium { L::DIM } else { L::HAIRLINE },
                    ),
                );
                if major && sy > left.top() + 14.0 && sy < left.bottom() - 8.0 {
                    lp.text(
                        egui::pos2(left.left() + left.width() * 0.5, sy - 5.0),
                        egui::Align2::CENTER_BOTTOM,
                        &format!("{tick}"),
                        mono.clone(),
                        L::MUTED,
                    );
                }
                tick += 50;
            }
        }
    }

    // ------------------------------------------------------------- editor

    fn editor_page(&mut self, ui: &mut egui::Ui) {
        let props_text_focused = self.text_focused;
        self.text_focused = false;
        let mut page_text_focused = false;
        let avail = ui.available_rect_before_wrap();
        let exporting = self.export_job.is_some();
        self.sync_multi_selection();
        self.last_avail = avail;
        if !self.view_init {
            self.view_init = true;
            // On narrow screens the side panel would crush the page;
            // it can be re-enabled from the top bar.
            if avail.width() < 760.0 {
                self.show_props = false;
            }
        }
        // Keep the page fitted until the user zooms manually. Refit on ANY
        // layout change (panels settling after the first frame, window
        // resize): a large threshold misses small corrections — the first
        // frame's rect differs from the settled one by less than a screen.
        if !self.user_zoomed && (self.fit_avail.size() - avail.size()).length() > 1.0 {
            self.fit_page();
            // The status bar / inspector are drawn BEFORE this panel, so they
            // still show the pre-refit zoom this frame. Ask for one more frame
            // so the readouts catch up (egui would otherwise go idle and freeze
            // the stale value after a window resize).
            ui.ctx().request_repaint();
        }

        // ---- input state
        let (scroll, ctrl, hover_pos, middle_down, space_down, alt_down) =
            ui.ctx().input(|i| {
                (
                    i.smooth_scroll_delta,
                    i.modifiers.ctrl,
                    i.pointer.hover_pos(),
                    i.pointer.button_down(egui::PointerButton::Middle),
                    i.key_down(egui::Key::Space),
                    i.modifiers.alt,
                )
            });
        let hand_mode = self.tool == Tool::Hand || space_down;
        let middle_delta = ui.ctx().input(|i| {
            if i.pointer.button_down(egui::PointerButton::Middle) {
                i.pointer.delta()
            } else {
                egui::Vec2::ZERO
            }
        });

        // wheel: ctrl = zoom toward cursor, plain = pan
        if !exporting {
            if let Some(hp) = hover_pos {
                if avail.contains(hp) && scroll != egui::Vec2::ZERO {
                    if ctrl && scroll.y != 0.0 {
                        let page_point = egui::pos2(
                            (hp.x - avail.min.x - self.pan.x) / self.zoom,
                            (hp.y - avail.min.y - self.pan.y) / self.zoom,
                        );
                        let factor = (scroll.y * 0.0015).exp().clamp(0.8, 1.25);
                        self.zoom = (self.zoom * factor).clamp(0.15, 2.5);
                        self.user_zoomed = true;
                        self.pan = egui::vec2(
                            hp.x - avail.min.x - page_point.x * self.zoom,
                            hp.y - avail.min.y - page_point.y * self.zoom,
                        );
                    } else {
                        self.pan += scroll;
                    }
                }
            }
        }

        let mut origin = avail.min + self.pan;
        let zoom = self.zoom;
        let mut page_rect = egui::Rect::from_min_size(
            origin,
            egui::vec2(PAGE_W * zoom, PAGE_H * zoom),
        );
        let bg_resp = ui.interact(
            avail,
            egui::Id::new("wordman_page_bg"),
            egui::Sense::click_and_drag(),
        );
        if bg_resp.dragged() && !exporting {
            self.pan += bg_resp.drag_delta();
            origin = avail.min + self.pan;
            page_rect = egui::Rect::from_min_size(
                origin,
                egui::vec2(PAGE_W * zoom, PAGE_H * zoom),
            );
        }
        if middle_delta != egui::Vec2::ZERO
            && !exporting
            && !bg_resp.dragged()
            && hover_pos.map(|p| avail.contains(p)).unwrap_or(false)
        {
            self.pan += middle_delta;
            origin = avail.min + self.pan;
            page_rect = egui::Rect::from_min_size(
                origin,
                egui::vec2(PAGE_W * zoom, PAGE_H * zoom),
            );
        }
        self.last_page_rect = page_rect;

        let painter = ui.painter().clone();

        // ---- desk dot grid (fades in with Snap)
        let spacing = L::chrome::DOT * zoom;
        if spacing >= 9.0 && self.snap_fade > 0.01 {
            let a = (36.0 * self.snap_fade) as u8;
            let col = egui::Color32::from_rgba_unmultiplied(120, 190, 210, a);
            let mut x = origin.x.rem_euclid(spacing);
            while x < avail.right() {
                let mut y = origin.y.rem_euclid(spacing);
                while y < avail.bottom() {
                    painter.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(1.6, 1.6)),
                        0.8,
                        col,
                    );
                    y += spacing;
                }
                x += spacing;
            }
        }

        // ---- rulers in their own gutters (the page paints over them)
        self.draw_rulers(&painter, avail, page_rect, zoom);

        // ---- page: soft shadow, paper gradient + subtle fibres, border
        let shadow = page_rect.translate(egui::vec2(7.0, 9.0));
        painter.rect_filled(
            shadow.expand(12.0),
            egui::Rounding::same(10.0),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 26),
        );
        painter.rect_filled(
            shadow.expand(6.0),
            egui::Rounding::same(7.0),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 38),
        );
        painter.rect_filled(
            shadow,
            egui::Rounding::same(4.0),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        );
        let bands = 16;
        let bh = page_rect.height() / bands as f32;
        for i in 0..bands {
            let t = i as f32 / (bands - 1) as f32;
            let c = L::mix_paper(t);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(page_rect.left(), page_rect.top() + i as f32 * bh),
                    egui::vec2(page_rect.width(), bh + 1.0),
                ),
                0.0,
                c,
            );
        }
        // Sparse deterministic paper fibres give the page a zine texture.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let fibres = ((page_rect.width() * page_rect.height()) / 1900.0)
            .clamp(36.0, 260.0) as usize;
        for _ in 0..fibres {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let fx = ((seed >> 33) as u32 as f32) / (u32::MAX as f32);
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let fy = ((seed >> 33) as u32 as f32) / (u32::MAX as f32);
            let alpha = 7 + ((seed >> 17) & 7) as u8;
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(
                        page_rect.left() + fx * page_rect.width(),
                        page_rect.top() + fy * page_rect.height(),
                    ),
                    egui::vec2(1.0, 1.0),
                ),
                0.0,
                egui::Color32::from_rgba_unmultiplied(92, 78, 54, alpha),
            );
        }
        painter.rect_stroke(
            page_rect,
            egui::Rounding::same(2.0),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(96, 94, 88)),
        );
        if self.snap_fade > 0.01 {
            let a = (15.0 * self.snap_fade) as u8;
            let col = egui::Color32::from_rgba_unmultiplied(L::TEAL.r(), L::TEAL.g(), L::TEAL.b(), a);
            for i in 0..=L::COLS {
                let dx = if i < L::COLS {
                    L::col_x(i)
                } else {
                    L::MARGIN + L::span_w(L::COLS)
                };
                let sx = origin.x + dx * zoom;
                painter.line_segment(
                    [
                        egui::pos2(sx, page_rect.top()),
                        egui::pos2(sx, page_rect.bottom()),
                    ],
                    egui::Stroke::new(1.0_f32, col),
                );
            }
        }

        // ---- elements (bare content; no title bars)
        let selected_id = self.selected;
        let snap = self.snap_enabled;
        let snap_size = self.snap_size;
        let z_gen = self.z_generation;
        let frame_start_doc = self.elements.clone();
        let others_geom: Vec<(u64, f32, f32, f32, f32)> = self
            .elements
            .iter()
            .map(|e| (e.id, e.x, e.y, e.w, e.h))
            .collect();
        let mut any_touched = false;
        let mut hovered_any = false;
        let mut guide_lines: Vec<[egui::Pos2; 2]> = Vec::new();
        let mut chips: Vec<(egui::Rect, String)> = Vec::new();
        let solid_rects: Vec<(u64, egui::Rect)> = self
            .elements
            .iter()
            .map(|e| {
                (
                    e.id,
                    egui::Rect::from_min_size(
                        origin + egui::vec2(e.x * zoom, e.y * zoom),
                        egui::vec2(e.w * zoom, e.h * zoom),
                    ),
                )
            })
            .collect();
        let n = self.elements.len();
        let drop_t = self.drop_in;
        let stagger = if n > 1 {
            L::motion::DROP_SPAN / (n - 1) as f32
        } else {
            0.0
        };

        for idx in 0..n {
            let el_id = self.elements[idx].id;
            let is_sel = selected_id == Some(el_id);
            // launch drop-in offset
            let mut off_y = 0.0;
            if let Some(all_t) = drop_t {
                let ti =
                    ((all_t - idx as f32 * stagger) / L::motion::DROP_DUR).clamp(0.0, 1.0);
                off_y = -(1.0 - ease_out_cubic(ti)) * L::motion::DROP_TRAVEL;
            }
            let mut drag_started = false;
            let mut drag_stopped = false;
            let mut gained_focus = false;
            let mut lost_focus = false;
            let mut applied_move = egui::Vec2::ZERO;
            {
                let el = &mut self.elements[idx];
                let screen_pos = origin + egui::vec2(el.x * zoom, el.y * zoom + off_y);
                let el_rect =
                    egui::Rect::from_min_size(screen_pos, egui::vec2(el.w * zoom, el.h * zoom));
                let editing = self.edit_mode == Some(el_id)
                    && matches!(el.kind, ElementKind::Text { .. });
                egui::Area::new(egui::Id::new(("wordman_element", z_gen, el_id)))
                    .current_pos(screen_pos)
                    .movable(false)
                    .interactable(false)
                    .order(egui::Order::Middle)
                    .show(ui.ctx(), |ui| {
                        ui.set_min_size(el_rect.size());
                        ui.set_clip_rect(ui.clip_rect().intersect(avail));
                        let mut painter = ui.painter().clone();
                        let is_text = matches!(el.kind, ElementKind::Text { .. });
                        let pad = L::typo::TEXT_PAD * zoom;

                        if !editing {
                            // ---- interaction
                            let sense = if hand_mode {
                                egui::Sense::hover()
                            } else {
                                egui::Sense::click_and_drag()
                            };
                            let resp = ui.interact(
                                el_rect,
                                egui::Id::new(("wm_el", el_id)),
                                sense,
                            );
                            if resp.hovered() && !hand_mode && !exporting {
                                hovered_any = true;
                                self.hover_id = Some(el_id);
                            }
                            if resp.clicked() {
                                any_touched = true;
                                let shift = ui.ctx().input(|i| i.modifiers.shift);
                                if shift {
                                    if let Some(pos) =
                                        self.multi_selection.iter().position(|id| *id == el_id)
                                    {
                                        self.multi_selection.remove(pos);
                                        if self.selected == Some(el_id) {
                                            self.selected = self.multi_selection.last().copied();
                                        }
                                    } else {
                                        self.multi_selection.push(el_id);
                                        self.selected = Some(el_id);
                                    }
                                } else {
                                    self.selected = Some(el_id);
                                    self.multi_selection = vec![el_id];
                                }
                            }
                            if resp.double_clicked() && is_text && !el.locked && !hand_mode {
                                self.edit_mode = Some(el_id);
                                self.selected = Some(el_id);
                                self.multi_selection = vec![el_id];
                                self.text_selection_range = None;
                                self.edit_focus_pending = Some(el_id);
                            }
                            let mut dragging = false;
                            if resp.drag_started() && !hand_mode && !middle_down && !el.locked {
                                let ptr = resp
                                    .interact_pointer_pos()
                                    .unwrap_or_else(|| el_rect.center());
                                let inner = el_rect.shrink(L::chrome::EDGE_GRAB);
                                if is_sel || !inner.contains(ptr) {
                                    dragging = true;
                                    any_touched = true;
                                    self.selected = Some(el_id);
                                    if !self.multi_selection.contains(&el_id) {
                                        self.multi_selection = vec![el_id];
                                    }
                                    drag_started = true;
                                }
                            }
                            if resp.dragged() && dragging {
                                let before_x = el.x;
                                let before_y = el.y;
                                let d = resp.drag_delta() / zoom;
                                el.x = (el.x + d.x).clamp(-120.0, PAGE_W - 24.0);
                                el.y = (el.y + d.y).clamp(-80.0, PAGE_H - 24.0);
                                if snap && !alt_down {
                                    el.x = (el.x / snap_size).round() * snap_size;
                                    el.y = (el.y / snap_size).round() * snap_size;
                                }
                                if !alt_down {
                                    // smart guides: other elements' edges/centres,
                                    // margins/column edges, and page centre
                                    let tol = L::chrome::GUIDE_TOL / zoom;
                                    let cand_x = [el.x, el.x + el.w / 2.0, el.x + el.w];
                                    let cand_y = [el.y, el.y + el.h / 2.0, el.y + el.h];
                                    let mut bx: Option<(f32, f32, f32)> = None;
                                    let mut by: Option<(f32, f32, f32)> = None;
                                    let consider =
                                        |line: f32, cand: &[f32; 3], best: &mut Option<(f32, f32, f32)>| {
                                            for c in cand {
                                                let dd = (line - c).abs();
                                                if dd < tol
                                                    && best
                                                        .map(|(bd, _, _)| dd < bd)
                                                        .unwrap_or(true)
                                                {
                                                    *best = Some((dd, line - c, line));
                                                }
                                            }
                                        };
                                    for o in others_geom.iter() {
                                        if o.0 == el_id {
                                            continue;
                                        }
                                        consider(o.1, &cand_x, &mut bx);
                                        consider(o.1 + o.3 / 2.0, &cand_x, &mut bx);
                                        consider(o.1 + o.3, &cand_x, &mut bx);
                                        consider(o.2, &cand_y, &mut by);
                                        consider(o.2 + o.4 / 2.0, &cand_y, &mut by);
                                        consider(o.2 + o.4, &cand_y, &mut by);
                                    }
                                    for i in 0..L::COLS {
                                        let left = L::col_x(i);
                                        consider(left, &cand_x, &mut bx);
                                        consider(left + L::COL, &cand_x, &mut bx);
                                        consider(left + L::COL / 2.0, &cand_x, &mut bx);
                                    }
                                    consider(PAGE_W / 2.0, &cand_x, &mut bx);
                                    consider(PAGE_H / 2.0, &cand_y, &mut by);
                                    consider(L::MARGIN, &cand_y, &mut by);
                                    consider(PAGE_H - L::MARGIN, &cand_y, &mut by);
                                    if let Some((_, sd, line)) = bx {
                                        el.x += sd;
                                        let sx = origin.x + line * zoom;
                                        guide_lines.push([
                                            egui::pos2(sx, page_rect.top()),
                                            egui::pos2(sx, page_rect.bottom()),
                                        ]);
                                    }
                                    if let Some((_, sd, line)) = by {
                                        el.y += sd;
                                        let sy = origin.y + line * zoom;
                                        guide_lines.push([
                                            egui::pos2(page_rect.left(), sy),
                                            egui::pos2(page_rect.right(), sy),
                                        ]);
                                    }
                                }
                                applied_move = egui::vec2(el.x - before_x, el.y - before_y);
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                            }
                            if resp.drag_stopped() {
                                drag_stopped = true;
                            }

                            // ---- background per kind
                            match &el.kind {
                                ElementKind::Text { .. } => {
                                    painter.rect_filled(
                                        el_rect,
                                        egui::Rounding::same(2.0),
                                        el.bg,
                                    );
                                }
                                ElementKind::Image { frame, .. } => match frame {
                                    ImageFrame::None => {
                                        painter.rect_filled(el_rect, 2.0, el.bg);
                                    }
                                    ImageFrame::Ink => {
                                        painter.rect_filled(el_rect, 2.0, L::PAPER);
                                        painter.rect_stroke(
                                            el_rect.shrink(2.0),
                                            2.0,
                                            egui::Stroke::new((2.0 * zoom).max(1.2), L::INK),
                                        );
                                    }
                                    ImageFrame::Polaroid | ImageFrame::Tape => {
                                        painter.rect_filled(el_rect, 2.0, L::PAPER);
                                        painter.rect_stroke(
                                            el_rect,
                                            2.0,
                                            egui::Stroke::new(
                                                1.0_f32,
                                                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 45),
                                            ),
                                        );
                                    }
                                },
                                ElementKind::Shape { .. } => {}
                            }

                            // ---- content
                            match &el.kind {
                                ElementKind::Text {
                                    text,
                                    font_size,
                                    font_kind,
                                    bold,
                                    italic,
                                    fg,
                                    align,
                                    underline,
                                    drop_cap,
                                    line_height,
                                    letter_spacing,
                                    runs,
                                } => {
                                    let content = el_rect.shrink(pad);
                                    let job = text_job_runs(
                                        text,
                                        runs,
                                        *font_size,
                                        *font_kind,
                                        *bold,
                                        *italic,
                                        *underline,
                                        *fg,
                                        *align,
                                        *drop_cap,
                                        *line_height,
                                        *letter_spacing,
                                        content.width(),
                                        zoom,
                                    );
                                    let galley = ui.fonts(|f| f.layout_job(job));
                                    // never silently clip: if it overflows, clip
                                    // AND flag it with a red marker
                                    let overflow = galley.rect.height() > content.height() + 0.5
                                        || galley.rect.width() > content.width() + 0.5;
                                    if overflow {
                                        painter = painter.with_clip_rect(el_rect);
                                    }
                                    painter.add(egui::Shape::galley(
                                        egui::pos2(
                                            content.min.x - galley.rect.min.x,
                                            content.min.y - galley.rect.min.y,
                                        ),
                                        galley,
                                        egui::Color32::WHITE,
                                    ));
                                    if overflow {
                                        draw_overflow_marker(&painter, el_rect, zoom);
                                    }
                                }
                                ElementKind::Image { frame, fit, crop, .. } => {
                                    if let Some(tex) = &el.texture {
                                        match frame {
                                            ImageFrame::None => {
                                                paint_image(&painter, el_rect.shrink(1.0), tex, *fit, *crop);
                                            }
                                            ImageFrame::Ink => {
                                                paint_image(
                                                    &painter,
                                                    el_rect.shrink(7.0 * zoom.max(1.0)),
                                                    tex,
                                                    *fit,
                                                    *crop,
                                                );
                                            }
                                            ImageFrame::Polaroid => {
                                                let inner = egui::Rect::from_min_size(
                                                    el_rect.min
                                                        + egui::vec2(
                                                            el_rect.width() * 0.06,
                                                            el_rect.height() * 0.06,
                                                        ),
                                                    egui::vec2(
                                                        el_rect.width() * 0.88,
                                                        el_rect.height() * 0.66,
                                                    ),
                                                );
                                                paint_image(&painter, inner, tex, *fit, *crop);
                                            }
                                            ImageFrame::Tape => {
                                                let inset = egui::vec2(
                                                    el_rect.width() * 0.08,
                                                    el_rect.height() * 0.08,
                                                );
                                                paint_image(
                                                    &painter,
                                                    el_rect.shrink2(inset),
                                                    tex,
                                                    *fit,
                                                    *crop,
                                                );
                                                // washi-tape corners
                                                let tape = egui::Color32::from_rgba_unmultiplied(
                                                    240, 214, 150, 205,
                                                );
                                                let corners = [
                                                    (el_rect.min, egui::vec2(1.0, 1.0)),
                                                    (
                                                        egui::pos2(el_rect.right(), el_rect.top()),
                                                        egui::vec2(-1.0, 1.0),
                                                    ),
                                                    (
                                                        egui::pos2(el_rect.left(), el_rect.bottom()),
                                                        egui::vec2(1.0, -1.0),
                                                    ),
                                                    (el_rect.max, egui::vec2(-1.0, -1.0)),
                                                ];
                                                for (c, dir) in corners {
                                                    let dn = dir.normalized();
                                                    let perp = egui::vec2(-dn.y, dn.x);
                                                    let cc = c + dn * 8.0;
                                                    let pts = [
                                                        cc + dn * 11.0 + perp * 4.5,
                                                        cc + dn * 11.0 - perp * 4.5,
                                                        cc - dn * 11.0 - perp * 4.5,
                                                        cc - dn * 11.0 + perp * 4.5,
                                                    ];
                                                    painter.add(egui::Shape::convex_polygon(
                                                        pts.to_vec(),
                                                        tape,
                                                        egui::Stroke::NONE,
                                                    ));
                                                }
                                            }
                                        }
                                    } else {
                                        painter.text(
                                            el_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "missing image",
                                            egui::FontId::proportional(11.0),
                                            L::MUTED,
                                        );
                                    }
                                }
                                ElementKind::Shape { shape, label, fg } => {
                                    draw_shape(&painter, el_rect, *shape, el.bg);
                                    if !label.trim().is_empty() {
                                        let fs = (el_rect
                                            .width()
                                            .min(el_rect.height())
                                            * 0.16)
                                            .clamp(9.0, 30.0);
                                        let max_chars = (((el_rect.width() - 12.0)
                                            / (fs * 0.62))
                                            .floor() as usize)
                                            .max(1);
                                        let mut text = label.trim().to_string();
                                        if text.chars().count() > max_chars {
                                            let keep = max_chars.saturating_sub(3).max(1);
                                            text = text.chars().take(keep).collect::<String>();
                                            text.push_str("...");
                                        }
                                        let clipped = painter.with_clip_rect(el_rect);
                                        clipped.text(
                                            el_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            text,
                                            egui::FontId::proportional(fs),
                                            *fg,
                                        );
                                    }
                                }
                            }

                            // ---- overhang hatch (part outside the page)
                            for strip in overhang_strips(el_rect, page_rect) {
                                painter.rect_filled(
                                    strip,
                                    0.0,
                                    egui::Color32::from_rgba_unmultiplied(
                                        L::RED.r(),
                                        L::RED.g(),
                                        L::RED.b(),
                                        26,
                                    ),
                                );
                                let cp = painter.with_clip_rect(strip);
                                let mut k = -strip.height();
                                while k < strip.width() + strip.height() {
                                    cp.line_segment(
                                        [
                                            egui::pos2(strip.left() + k, strip.bottom()),
                                            egui::pos2(
                                                strip.left() + k + strip.height(),
                                                strip.top(),
                                            ),
                                        ],
                                        egui::Stroke::new(
                                            1.0_f32,
                                            egui::Color32::from_rgba_unmultiplied(
                                                L::RED.r(),
                                                L::RED.g(),
                                                L::RED.b(),
                                                64,
                                            ),
                                        ),
                                    );
                                    k += 7.0;
                                }
                            }

                            // ---- hover outline (animated)
                            if self.hover_id == Some(el_id)
                                && self.selected != Some(el_id)
                                && !editing
                                && !exporting
                            {
                                let a = ease_out_cubic(self.hover_t);
                                if a > 0.02 {
                                    painter.rect_stroke(
                                        el_rect,
                                        2.0,
                                        egui::Stroke::new(
                                            1.5_f32,
                                            egui::Color32::from_rgba_unmultiplied(
                                                L::TEAL.r(),
                                                L::TEAL.g(),
                                                L::TEAL.b(),
                                                (210.0 * a) as u8,
                                            ),
                                        ),
                                    );
                                }
                            }

                            if self.multi_selection.contains(&el_id)
                                && self.selected != Some(el_id)
                                && !exporting
                            {
                                painter.rect_stroke(
                                    el_rect,
                                    1.0,
                                    egui::Stroke::new(
                                        1.5_f32,
                                        egui::Color32::from_rgba_unmultiplied(
                                            L::TEAL.r(),
                                            L::TEAL.g(),
                                            L::TEAL.b(),
                                            190,
                                        ),
                                    ),
                                );
                            }
                            // ---- selection box + 8 handles
                            if self.selected == Some(el_id) {
                                let a = ease_out_cubic(self.sel_anim_t);
                                painter.rect_stroke(
                                    el_rect,
                                    1.0,
                                    egui::Stroke::new(
                                        L::chrome::OUTLINE,
                                        egui::Color32::from_rgba_unmultiplied(
                                            L::TEAL.r(),
                                            L::TEAL.g(),
                                            L::TEAL.b(),
                                            (255.0 * a) as u8,
                                        ),
                                    ),
                                );
                                if !el.locked && !hand_mode {
                                    let hs = L::chrome::HANDLE;
                                    let fr = [
                                        (0.0f32, 0.0f32),
                                        (0.5, 0.0),
                                        (1.0, 0.0),
                                        (1.0, 0.5),
                                        (1.0, 1.0),
                                        (0.5, 1.0),
                                        (0.0, 1.0),
                                        (0.0, 0.5),
                                    ];
                                    let is_image =
                                        matches!(el.kind, ElementKind::Image { .. });
                                    for (di, (fx, fy)) in fr.iter().enumerate() {
                                        let hc = el_rect.min
                                            + egui::vec2(
                                                el_rect.width() * fx,
                                                el_rect.height() * fy,
                                            );
                                        let hr = egui::Rect::from_center_size(
                                            hc,
                                            egui::vec2(hs, hs),
                                        );
                                        let hresp = ui.interact(
                                            hr,
                                            egui::Id::new(("wm_handle", di, el_id)),
                                            egui::Sense::click_and_drag(),
                                        );
                                        if hresp.hovered() {
                                            ui.ctx().set_cursor_icon(match di {
                                                0 | 4 => egui::CursorIcon::ResizeNwSe,
                                                2 | 6 => egui::CursorIcon::ResizeNeSw,
                                                1 | 5 => egui::CursorIcon::ResizeVertical,
                                                _ => egui::CursorIcon::ResizeHorizontal,
                                            });
                                        }
                                        if hresp.drag_started() {
                                            if self.pending_undo.is_none() {
                                                self.pending_undo =
                                                    Some(frame_start_doc.clone());
                                            }
                                            self.resize_aspect = if is_image {
                                                Some(el.h / el.w.max(1.0))
                                            } else {
                                                None
                                            };
                                        }
                                        if hresp.dragged() && !middle_down {
                                            let d = hresp.drag_delta() / zoom;
                                            let shift = ui.ctx().input(|i| i.modifiers.shift);
                                            apply_resize(
                                                el,
                                                di,
                                                d,
                                                self.resize_aspect,
                                                shift,
                                            );
                                            any_touched = true;
                                            self.selected = Some(el_id);
                                        }
                                        if hresp.drag_stopped() {
                                            drag_stopped = true;
                                            self.resize_aspect = None;
                                        }
                                        painter.rect_filled(
                                            hr,
                                            1.5,
                                            if hresp.hovered() {
                                                L::TEAL
                                            } else {
                                                L::PAPER
                                            },
                                        );
                                        painter.rect_stroke(
                                            hr,
                                            1.5,
                                            egui::Stroke::new(1.2_f32, L::INK),
                                        );
                                    }
                                }
                                // floating chip ABOVE the element (flips below near the top)
                                let chip_text = format!(
                                    "{}  ·  {:.0},{:.0}{}",
                                    el.label(),
                                    el.x,
                                    el.y,
                                    if el.locked { "  ·  LOCKED" } else { "" },
                                );
                                chips.push((el_rect, chip_text));
                            }
                        } else {
                            // ---- live text editing
                            let (
                                text,
                                font_size,
                                font_kind,
                                bold,
                                italic,
                                fg,
                                align,
                                underline,
                                drop_cap,
                                line_height,
                                letter_spacing,
                                runs,
                            ) = match &mut el.kind {
                                ElementKind::Text {
                                    text,
                                    font_size,
                                    font_kind,
                                    bold,
                                    italic,
                                    fg,
                                    align,
                                    underline,
                                    drop_cap,
                                    line_height,
                                    letter_spacing,
                                    runs,
                                    ..
                                } => (
                                    text,
                                    *font_size,
                                    *font_kind,
                                    *bold,
                                    *italic,
                                    *fg,
                                    *align,
                                    *underline,
                                    *drop_cap,
                                    *line_height,
                                    *letter_spacing,
                                    runs,
                                ),
                                _ => unreachable!(),
                            };
                            let runs_snapshot = runs.clone();
                            painter.rect_filled(
                                el_rect,
                                egui::Rounding::same(2.0),
                                el.bg,
                            );
                            let content = el_rect.shrink(pad);
                            let line_h = (if line_height > 0.0 {
                                font_size * line_height
                            } else {
                                crate::layout::line_height_for(font_size)
                            } * zoom)
                                .max(6.0);
                            let rows =
                                ((content.height() / line_h).floor() as usize).clamp(1, 200);
                            let mut layouter = move |ui2: &egui::Ui,
                                                    s: &str,
                                                    wrap_width: f32| {
                                let job = text_job_runs(
                                    s,
                                    &runs_snapshot,
                                    font_size,
                                    font_kind,
                                    bold,
                                    italic,
                                    underline,
                                    fg,
                                    align,
                                    drop_cap,
                                    line_height,
                                    letter_spacing,
                                    wrap_width,
                                    zoom,
                                );
                                ui2.fonts(|f| f.layout_job(job))
                            };
                            let resp = ui.put(
                                content,
                                egui::TextEdit::multiline(text)
                                    .id(egui::Id::new(("wm_text_edit", el_id)))
                                    .layouter(&mut layouter)
                                    .desired_width(content.width())
                                    .desired_rows(rows)
                                    .frame(false),
                            );
                            if self.edit_focus_pending == Some(el_id) {
                                resp.request_focus();
                                self.edit_focus_pending = None;
                            }
                            if resp.clicked() || resp.has_focus() {
                                any_touched = true;
                                self.selected = Some(el_id);
                                if let Some(state) =
                                    egui::text_edit::TextEditState::load(ui.ctx(), resp.id)
                                {
                                    if let Some(range) = state.cursor.char_range() {
                                        let sorted = range.sorted();
                                        let start = sorted[0].index;
                                        let end = sorted[1].index;
                                        let char_count = text.chars().count();
                                        if start < end && end <= char_count {
                                            self.text_selection_range = Some((el_id, start, end));
                                        }
                                    }
                                }
                            }
                            normalize_text_runs(runs, text.chars().count());
                            if resp.has_focus() {
                                page_text_focused = true;
                                self.text_edit_id = Some(resp.id);
                            }
                            if resp.gained_focus() {
                                gained_focus = true;
                            }
                            if resp.lost_focus() {
                                lost_focus = true;
                                if self.edit_mode == Some(el_id) {
                                    self.edit_mode = None;
                                }
                            }
                            // Live editing also flags overflow (width or height).
                            {
                                let job = text_job_runs(
                                    text,
                                    runs,
                                    font_size,
                                    font_kind,
                                    bold,
                                    italic,
                                    underline,
                                    fg,
                                    align,
                                    drop_cap,
                                    line_height,
                                    letter_spacing,
                                    content.width(),
                                    zoom,
                                );
                                let galley = ui.fonts(|f| f.layout_job(job));
                                if galley.rect.height() > content.height() + 0.5
                                    || galley.rect.width() > content.width() + 0.5
                                {
                                    draw_overflow_marker(&painter, el_rect, zoom);
                                }
                            }
                            // selection box while editing (no handles)
                            painter.rect_stroke(
                                el_rect,
                                1.0,
                                egui::Stroke::new(
                                    L::chrome::OUTLINE,
                                    egui::Color32::from_rgba_unmultiplied(
                                        L::TEAL.r(),
                                        L::TEAL.g(),
                                        L::TEAL.b(),
                                        220,
                                    ),
                                ),
                            );
                        }
                    });
            }
            if applied_move != egui::Vec2::ZERO && self.multi_selection.len() > 1 {
                let group_ids: Vec<u64> = self.multi_selection.clone();
                for other in self.elements.iter_mut() {
                    if other.id != el_id
                        && group_ids.contains(&other.id)
                        && !other.locked
                    {
                        other.x = (other.x + applied_move.x).clamp(-120.0, PAGE_W - 24.0);
                        other.y = (other.y + applied_move.y).clamp(-80.0, PAGE_H - 24.0);
                    }
                }
            }
            if (drag_started || gained_focus) && self.pending_undo.is_none() {
                self.pending_undo = Some(frame_start_doc.clone());
            }
            if drag_stopped || lost_focus {
                if let Some(pre) = self.pending_undo.take() {
                    self.commit_history(pre);
                }
            }
        }

        // ---- background click: deselect, or place with the Text/Image tool
        if bg_resp.clicked() && !any_touched && !hand_mode && !exporting {
            if let Some(p) = bg_resp.interact_pointer_pos() {
                let doc_pos = page_rect.min + (p - page_rect.min) / zoom.max(0.01);
                match self.tool {
                    Tool::Text => self.add_text_box_at(doc_pos),
                    Tool::Image => {
                        let idx =
                            (self.add_cycle % assets::BUILTIN_NAMES.len() as u64) as usize;
                        self.add_cycle += 1;
                        self.add_image_asset_at(ui.ctx(), idx, doc_pos);
                    }
                    _ => self.selected = None,
                }
            }
        }
        if !hovered_any {
            self.hover_id = None;
        }

        // ---- foreground overlay: smart guides + selection chips.
        // Paint directly on a foreground layer instead of an egui::Area:
        // any full-canvas Area registers hover widgets that swallow pointer
        // events before they reach the elements underneath.
        let overlay = ui
            .ctx()
            .layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("wm_chips"),
            ))
            .with_clip_rect(avail);
        {
            let painter = &overlay;
            for g in &guide_lines {
                painter.line_segment(*g, egui::Stroke::new(1.0_f32, L::MAGENTA));
            }
            for (r, text) in &chips {
                let chip_font = font_mono(10.0);
                let chip_color = egui::Color32::from_rgb(190, 240, 250);
                let galley = painter.layout_no_wrap(text.clone(), chip_font, chip_color);
                let w = galley.size().x + 18.0;
                let h = 18.0;
                let min_top = avail.top() + L::chrome::RULER + 4.0;
                let max_bottom = avail.bottom() - 4.0;
                let max_x = (avail.right() - w - 4.0).max(avail.left() + 4.0);
                let x = (r.center().x - w / 2.0).clamp(avail.left() + 4.0, max_x);
                let above = egui::Rect::from_min_size(
                    egui::pos2(x, r.top() - h - 4.0),
                    egui::vec2(w, h),
                );
                let below = egui::Rect::from_min_size(
                    egui::pos2(x, r.bottom() + 4.0),
                    egui::vec2(w, h),
                );
                let left_y = r.top().clamp(min_top, (max_bottom - h).max(min_top));
                let left = egui::Rect::from_min_size(
                    egui::pos2(r.left() - w - 6.0, left_y),
                    egui::vec2(w, h),
                );
                let right = egui::Rect::from_min_size(
                    egui::pos2(r.right() + 6.0, left_y),
                    egui::vec2(w, h),
                );
                let inside = egui::Rect::from_min_size(
                    egui::pos2(r.left() + 4.0, r.top() + 4.0),
                    egui::vec2(w, h),
                );
                let collides = |cr: egui::Rect| {
                    solid_rects.iter().any(|(id, rr)| {
                        Some(*id) != selected_id && cr.intersects(rr.expand(2.0))
                    })
                };
                let in_canvas = |cr: egui::Rect| {
                    cr.left() >= avail.left() + 4.0
                        && cr.right() <= avail.right() - 4.0
                        && cr.top() >= min_top
                        && cr.bottom() <= max_bottom
                };
                // Above by default; flip below near the top; if the dense page
                // leaves no free gap, sit in the desk gutter beside the element
                // rather than cover any content.
                let candidates = [above, below, left, right, inside];
                let cr = candidates
                    .iter()
                    .copied()
                    .find(|cr| in_canvas(*cr) && !collides(*cr))
                    .or_else(|| candidates.iter().copied().find(|cr| in_canvas(*cr) && *cr != inside))
                    .unwrap_or_else(|| {
                        candidates
                            .iter()
                            .copied()
                            .find(|cr| in_canvas(*cr))
                            .unwrap_or(below)
                    });
                painter.rect_filled(
                    cr,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(10, 13, 22, 235),
                );
                painter.rect_stroke(
                    cr,
                    4.0,
                    egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgba_unmultiplied(
                            L::TEAL.r(),
                            L::TEAL.g(),
                            L::TEAL.b(),
                            170,
                        ),
                    ),
                );
                let text_pos = cr.center() - galley.size() / 2.0;
                painter.galley(text_pos, galley, chip_color);
            }
        }

        // ---- cursor
        let cursor = if hand_mode || middle_down {
            if bg_resp.dragged() || middle_down {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            }
        } else {
            match self.tool {
                Tool::Text | Tool::Image => egui::CursorIcon::Crosshair,
                _ => egui::CursorIcon::Default,
            }
        };
        ui.ctx().set_cursor_icon(cursor);

        self.text_focused = props_text_focused || page_text_focused;
    }

    // ------------------------------------------------------------ top bar

    fn top_bar(&mut self, ctx: &egui::Context) -> ToolbarAct {
        let mut act = ToolbarAct::None;
        let mut show_props_local = self.show_props;
        let mode = self.mode;
        let screen_w = ctx.screen_rect().width();
        let doc_label = format!(
            "{}{}",
            self.document_title(),
            if self.document_dirty() { " *" } else { "" }
        );
        let recent = self.recent_files.clone();
        let agent_badge = self
            .agent_activity
            .as_ref()
            .filter(|(_, at)| at.elapsed().as_secs_f32() < 3.0)
            .map(|(name, _)| name.clone());
        let agent_read_only = self.agent_read_only;
        egui::TopBottomPanel::top("wordman_top")
            .frame(
                egui::Frame::none()
                    .fill(L::PANEL)
                    .inner_margin(egui::Margin {
                        top: 6.0,
                        bottom: 8.0,
                        left: L::space::MD,
                        right: L::space::MD,
                    }),
            )
            .show(ctx, |ui| {
                let wide = screen_w >= L::chrome::COLLAPSE_W;
                ui.horizontal(|ui| {
                    // logo lockup
                    ui.with_layout(
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let (tile, _) = ui.allocate_exact_size(
                                egui::vec2(28.0, 28.0),
                                egui::Sense::hover(),
                            );
                            draw_logo_tile(ui.painter(), tile);
                            ui.add_space(8.0);
                            wordmark(ui, 17.0);
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(doc_label)
                                    .font(font_mono(10.5))
                                    .color(L::MUTED),
                            )
                            .on_hover_text("Current document ( * = unsaved changes)");
                            if let Some(badge) = &agent_badge {
                                ui.add_space(4.0);
                                egui::Frame::none()
                                    .fill(L::TEAL_DARK)
                                    .rounding(egui::Rounding::same(4.0))
                                    .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(format!("AGENT · {badge}"))
                                                .font(font_mono(9.0))
                                                .color(egui::Color32::WHITE),
                                        );
                                    });
                            }
                            if agent_read_only {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("READ ONLY")
                                        .font(font_mono(9.0))
                                        .color(L::AMBER),
                                );
                            }
                        },
                    );
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            // ENTER CITY VIEW first → right-most → never clipped
                            let entering = mode == Mode::Editor;
                            let (label, glowing) = if entering {
                                ("ENTER CITY VIEW", true)
                            } else if mode == Mode::Entering {
                                ("«  EDITOR", true)
                            } else {
                                ("RETURNING…", false)
                            };
                            if enter_city_button(ui, label, glowing) {
                                act = if entering {
                                    ToolbarAct::EnterCity
                                } else {
                                    ToolbarAct::BackToEditor
                                };
                            }
                            if !wide {
                                ui.menu_button(
                                    egui::RichText::new("More").font(font_bold(11.5)),
                                    |ui| {
                                        secondary_menu(ui, &mut act, &mut show_props_local, &recent);
                                    },
                                )
                                .response
                                .on_hover_text("Toolbar controls");
                            } else {
                                let mut inspector = show_props_local;
                                if bevel_button(ui, "Inspector", 0.0, inspector)
                                    .on_hover_text("Show/hide the inspector")
                                    .clicked()
                                {
                                    inspector = !inspector;
                                    show_props_local = inspector;
                                }
                                if bevel_button(ui, "Fit page", 0.0, false)
                                    .on_hover_text("Fit page to window (F)")
                                    .clicked()
                                {
                                    act = ToolbarAct::Fit;
                                }
                                if bevel_button(ui, "100%", 0.0, false)
                                    .on_hover_text("Actual size (100%)")
                                    .clicked()
                                {
                                    act = ToolbarAct::ActualSize;
                                }
                                if bevel_button(ui, "Reset", 0.0, false)
                                    .on_hover_text("Reset to the sample document")
                                    .clicked()
                                {
                                    act = ToolbarAct::ResetSample;
                                }
                                if bevel_button(ui, "Save", 0.0, false)
                                    .on_hover_text("Save now (Ctrl+S)")
                                    .clicked()
                                {
                                    act = ToolbarAct::Save;
                                }
                                if bevel_button(ui, "Redo", 0.0, false)
                                    .on_hover_text("Redo (Ctrl+Shift+Z / Ctrl+Y)")
                                    .clicked()
                                {
                                    act = ToolbarAct::Redo;
                                }
                                if bevel_button(ui, "Undo", 0.0, false)
                                    .on_hover_text("Undo (Ctrl+Z)")
                                    .clicked()
                                {
                                    act = ToolbarAct::Undo;
                                }
                                ui.menu_button(
                                    egui::RichText::new("Insert").font(font_bold(11.5)),
                                    |ui| insert_menu(ui, &mut act),
                                )
                                .response
                                .on_hover_text("Add text, image, shape, or preset");
                                ui.menu_button(
                                    egui::RichText::new("File").font(font_bold(11.5)),
                                    |ui| file_menu(ui, &mut act, &recent),
                                )
                                .response
                                .on_hover_text("New, open, save, templates, themes, import/export");
                            }
                        },
                    );
                });
                // brand spectrum rule along the header's bottom edge
                let r = ui.max_rect();
                spectrum_rule(ui.painter(), r);
            });
        self.show_props = show_props_local;
        act
    }

    // ------------------------------------------------------------ tool rail

    fn tool_rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("wordman_rail")
            .exact_width(L::chrome::RAIL_W)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(L::PANEL)
                    .inner_margin(egui::Margin::symmetric(6.0, 10.0)),
            )
            .show(ctx, |ui| {
                let tools = [Tool::Select, Tool::Text, Tool::Image, Tool::Hand];
                for t in tools {
                    let active = self.tool == t;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                    let painter = ui.painter();
                    let bg = if active {
                        L::TEAL_DARK
                    } else if resp.hovered() {
                        L::PANEL_HI
                    } else {
                        L::PANEL
                    };
                    painter.rect_filled(rect, egui::Rounding::same(7.0), bg);
                    if active {
                        painter.rect_stroke(
                            rect,
                            egui::Rounding::same(7.0),
                            egui::Stroke::new(1.2_f32, L::TEAL),
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(ui.max_rect().left() + 1.0, rect.top() + 5.0),
                                egui::vec2(2.0, rect.height() - 10.0),
                            ),
                            egui::Rounding::same(1.0),
                            L::TEAL,
                        );
                    }
                    let inner = rect.shrink(1.8);
                    let hi = if resp.is_pointer_button_down_on() {
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 110)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 30)
                    };
                    let lo = egui::Color32::from_rgba_unmultiplied(0, 0, 0, 95);
                    painter.line_segment(
                        [egui::pos2(inner.left(), inner.bottom()), egui::pos2(inner.left(), inner.top())],
                        egui::Stroke::new(1.0_f32, hi),
                    );
                    painter.line_segment(
                        [egui::pos2(inner.left(), inner.top()), egui::pos2(inner.right(), inner.top())],
                        egui::Stroke::new(1.0_f32, hi),
                    );
                    painter.line_segment(
                        [egui::pos2(inner.right(), inner.top()), egui::pos2(inner.right(), inner.bottom())],
                        egui::Stroke::new(1.0_f32, lo),
                    );
                    painter.line_segment(
                        [egui::pos2(inner.left(), inner.bottom()), egui::pos2(inner.right(), inner.bottom())],
                        egui::Stroke::new(1.0_f32, lo),
                    );
                    let col = if active {
                        egui::Color32::WHITE
                    } else {
                        L::MUTED
                    };
                    let c = rect.center();
                    match t {
                        Tool::Select => icon_cursor(painter, c, col),
                        Tool::Text => icon_text(painter, c, col),
                        Tool::Image => icon_image(painter, c, col),
                        Tool::Hand => icon_hand(painter, c, col),
                    }
                    let hint = match t {
                        Tool::Select => "Select — V (or click an element)",
                        Tool::Text => "Text box — T (click the page to place)",
                        Tool::Image => "Image — I (click the page to place; files can also be dropped)",
                        Tool::Hand => "Pan — H (or hold Space / middle-drag)",
                    };
                    let resp = resp.on_hover_text(hint);
                    if resp.clicked() {
                        self.tool = t;
                    }
                    ui.add_space(6.0);
                }
            });
    }

    // ---------------------------------------------------------- status bar

    fn status_bar(&mut self, ctx: &egui::Context) {
        // Pre-compute everything the bar shows (immutable reads of self end
        // here, so the panel closure only needs the snap controls).
        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let mut coord_text = String::from("x ----  y ----");
        if let Some(p) = hover_pos {
            if self.last_page_rect.width() > 1.0
                && self.last_avail.contains(p)
            {
                let doc = (p - self.last_page_rect.min) / self.zoom.max(0.01);
                if doc.x > -400.0 && doc.y > -400.0 && doc.x < PAGE_W + 400.0 && doc.y < PAGE_H + 400.0
                {
                    coord_text = format!("x {:>4.0}  y {:>4.0}", doc.x, doc.y);
                }
            }
        }
        let zoom_text = format!("{:.0}%", self.zoom * 100.0);
        let count = self.elements.len();
        let notice_text: Option<String> = self
            .agent_activity
            .as_ref()
            .filter(|(_, at)| at.elapsed().as_secs_f32() < 3.0)
            .map(|(name, _)| format!("AGENT · {name}"))
            .or_else(|| {
                self.status_notice
                    .as_ref()
                    .filter(|(_, at)| at.elapsed().as_secs_f32() < 4.5)
                    .map(|(msg, _)| msg.clone())
            });
        let mm_els: Vec<(egui::Rect, egui::Color32, u8)> = self
            .elements
            .iter()
            .map(|e| {
                let r = egui::Rect::from_min_size(egui::pos2(e.x, e.y), egui::vec2(e.w, e.h));
                let (col, a) = match &e.kind {
                    ElementKind::Text { text, .. } => {
                        let w = (70.0 + (text.chars().count() as f32 / 4.0).min(160.0)) as u8;
                        (L::TEAL, w)
                    }
                    ElementKind::Image { .. } => (L::AMBER, 200),
                    ElementKind::Shape { .. } => (L::RED, 200),
                };
                (r, col, a)
            })
            .collect();
        let sel_rect: Option<egui::Rect> = self.selected.and_then(|id| {
            self.elements.iter().find(|e| e.id == id).map(|e| {
                egui::Rect::from_min_size(egui::pos2(e.x, e.y), egui::vec2(e.w, e.h))
            })
        });
        let view_rect: Option<egui::Rect> = if self.last_page_rect.width() > 1.0 {
            let z = self.zoom.max(0.01);
            let a = (self.last_avail.min - self.last_page_rect.min) / z;
            let b = (self.last_avail.max - self.last_page_rect.min) / z;
            Some(
                egui::Rect::from_two_pos(egui::pos2(a.x, a.y), egui::pos2(b.x, b.y))
                    .intersect(egui::Rect::from_min_size(
                        egui::pos2(0.0, 0.0),
                        egui::vec2(PAGE_W, PAGE_H),
                    )),
            )
        } else {
            None
        };

        egui::TopBottomPanel::bottom("wordman_status")
            .frame(
                egui::Frame::none()
                    .fill(L::PANEL)
                    .inner_margin(egui::Margin {
                        top: 6.0,
                        bottom: 6.0,
                        left: L::space::MD,
                        right: 10.0,
                    }),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(panel_rect.left(), panel_rect.top()),
                        egui::pos2(panel_rect.right(), panel_rect.top()),
                    ],
                    egui::Stroke::new(1.0_f32, L::HAIRLINE),
                );
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(coord_text)
                            .font(font_mono(10.5))
                            .color(L::MUTED),
                    )
                    .on_hover_text("Cursor coordinates in page pixels");
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("ZOOM {zoom_text}"))
                            .font(font_mono(11.0))
                            .strong()
                            .color(L::TEAL),
                    )
                    .on_hover_text("True canvas zoom");
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("{count} ELEMENTS"))
                            .font(font_mono(10.0))
                            .color(L::DIM),
                    );
                    ui.separator();
                    if bevel_button(
                        ui,
                        if self.snap_enabled { "Snap ON" } else { "Snap OFF" },
                        70.0,
                        self.snap_enabled,
                    )
                    .on_hover_text("Snap to grid (hold Alt while dragging to bypass)")
                    .clicked()
                    {
                        self.snap_enabled = !self.snap_enabled;
                    }
                    let mut ss = self.snap_size;
                    egui::ComboBox::from_id_salt("snap_grid")
                        .selected_text(format!("{:.0} px", ss))
                        .width(62.0)
                        .show_ui(ui, |ui| {
                            for v in [4.0f32, 8.0, 16.0] {
                                ui.selectable_value(&mut ss, v, format!("{:.0} px", v));
                            }
                        });
                    self.snap_size = ss;
                    if let Some(notice) = &notice_text {
                        ui.separator();
                        let clipped: String = notice.chars().take(42).collect();
                        ui.label(
                            egui::RichText::new(clipped)
                                .font(font_ui(10.0))
                                .color(L::TEAL),
                        );
                    }

                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let reserve = L::chrome::MINIMAP_W + 76.0;
                            let (mrect, resp) = ui.allocate_exact_size(
                                egui::vec2(reserve, L::chrome::MINIMAP_H),
                                egui::Sense::hover(),
                            );
                            let map_rect = egui::Rect::from_min_size(
                                egui::pos2(mrect.right() - L::chrome::MINIMAP_W, mrect.top()),
                                egui::vec2(L::chrome::MINIMAP_W, L::chrome::MINIMAP_H),
                            );
                            let painter = ui.painter();
                            draw_minimap(
                                painter,
                                map_rect,
                                &mm_els,
                                sel_rect.as_ref(),
                                view_rect.as_ref(),
                            );
                            painter.text(
                                egui::pos2(map_rect.left() - 8.0, mrect.center().y - 7.0),
                                egui::Align2::RIGHT_CENTER,
                                "CITY MAP",
                                font_bold(9.0),
                                L::TEAL,
                            );
                            painter.text(
                                egui::pos2(map_rect.left() - 8.0, mrect.center().y + 6.0),
                                egui::Align2::RIGHT_CENTER,
                                "ENTER CITY",
                                font_mono(8.0),
                                L::DIM,
                            );
                            resp.on_hover_text(
                                "Live page minimap — enter City View to watch the footprints rise",
                            );
                        },
                    );
                });
            });
    }

    // ------------------------------------------------------------ city views

    fn city_panel(&mut self, ctx: &egui::Context) -> bool {
        let mut back_clicked = false;
        let mut cinema_toggle = false;
        let mut hour_local = self.day_t * 24.0;
        let mut day_auto_local = self.day_auto;
        let cinema_on = self.cinema;
        let mut presentation_toggle = false;
        let presentation = self.presentation;
        let mut cam_local = self.camera;
        let transitioning = matches!(self.mode, Mode::Entering | Mode::Leaving);
        let dt = self.last_dt;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(L::INK))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                if !transitioning
                    && self.city_recording.is_none()
                    && ui.ctx().input(|i| i.key_pressed(egui::Key::P))
                {
                    presentation_toggle = true;
                }

                // flight input
                let drag_resp = ui.interact(
                    avail,
                    egui::Id::new("wordman_city_drag"),
                    egui::Sense::click_and_drag(),
                );
                if !transitioning {
                    // any hands-on input hands control back from cinema orbit
                    if self.cinema {
                        let hands_on = drag_resp.dragged()
                            || ui.ctx().input(|i| {
                                i.key_down(egui::Key::W)
                                    || i.key_down(egui::Key::S)
                                    || i.key_down(egui::Key::A)
                                    || i.key_down(egui::Key::D)
                                    || i.key_down(egui::Key::ArrowUp)
                                    || i.key_down(egui::Key::ArrowDown)
                                    || i.key_down(egui::Key::ArrowLeft)
                                    || i.key_down(egui::Key::ArrowRight)
                                    || i.key_down(egui::Key::Space)
                                    || i.key_down(egui::Key::E)
                                    || i.key_down(egui::Key::C)
                                    || i.key_down(egui::Key::Q)
                                    || i.smooth_scroll_delta != egui::Vec2::ZERO
                            });
                        if hands_on {
                            self.cinema = false;
                        }
                    }
                    // fly-to animation (click a building to visit it)
                    let mut anim_done = false;
                    if let Some(anim) = &mut self.cam_anim {
                        anim.t += dt / anim.dur;
                        let e = city::ease_in_out(anim.t.min(1.0));
                        cam_local.pos = V3::new(
                            anim.from_pos.x + (anim.to_pos.x - anim.from_pos.x) * e,
                            anim.from_pos.y + (anim.to_pos.y - anim.from_pos.y) * e,
                            anim.from_pos.z + (anim.to_pos.z - anim.from_pos.z) * e,
                        );
                        let mut dyaw = anim.to_yaw - anim.from_yaw;
                        while dyaw > std::f32::consts::PI {
                            dyaw -= std::f32::consts::TAU;
                        }
                        while dyaw < -std::f32::consts::PI {
                            dyaw += std::f32::consts::TAU;
                        }
                        cam_local.yaw = anim.from_yaw + dyaw * e;
                        cam_local.pitch =
                            anim.from_pitch + (anim.to_pitch - anim.from_pitch) * e;
                        anim_done = anim.t >= 1.0;
                    }
                    if anim_done {
                        self.cam_anim = None;
                    }
                    if self.cam_anim.is_some() && drag_resp.dragged() {
                        self.cam_anim = None;
                    }
                    // double-click: fly back to the page and edit that building
                    let mut dbl_edit = false;
                    if drag_resp.double_clicked() {
                        if let Some(mp) = drag_resp.interact_pointer_pos() {
                            let map_hit = !self.cinema
                                && avail.width() > 560.0
                                && mp.x >= avail.right() - 168.0
                                && mp.y <= avail.top() + 12.0 + 116.0;
                            let in_hud = (mp.x < avail.left() + 300.0
                                && mp.y < avail.top() + 150.0)
                                || mp.y > avail.bottom() - 76.0
                                || map_hit;
                            if !in_hud {
                                if let Some(snap) = &self.snapshot {
                                    if let Some(bi) =
                                        city::pick_building(&cam_local, snap, mp, avail, 1.0)
                                    {
                                        let bid = snap.buildings[bi].id;
                                        self.pending_edit = Some(bid);
                                        self.start_leaving();
                                        dbl_edit = true;
                                    }
                                }
                            }
                        }
                    }
                    if self.cam_anim.is_none() && !dbl_edit && drag_resp.clicked() {
                        if let Some(mp) = drag_resp.interact_pointer_pos() {
                            let map_hit = !self.cinema
                                && avail.width() > 560.0
                                && mp.x >= avail.right() - 168.0
                                && mp.y <= avail.top() + 12.0 + 116.0;
                            let in_hud = (mp.x < avail.left() + 300.0
                                && mp.y < avail.top() + 150.0)
                                || mp.y > avail.bottom() - 76.0
                                || map_hit;
                            if !in_hud {
                                let picked = self.snapshot.as_ref().and_then(|snap| {
                                    city::pick_building(&cam_local, snap, mp, avail, 1.0)
                                        .and_then(|bi| {
                                            snap.building_center(bi).map(|c| (bi, c))
                                        })
                                });
                                if let Some((bi, center)) = picked {
                                    let (minx, maxx, minz, maxz) = {
                                        let b = &self.snapshot.as_ref().unwrap().buildings[bi];
                                        (b.minx, b.maxx, b.minz, b.maxz)
                                    };
                                    let diag = ((maxx - minx).powi(2)
                                        + (maxz - minz).powi(2))
                                        .sqrt();
                                    let mut ax = cam_local.pos.x - center.x;
                                    let mut az = cam_local.pos.z - center.z;
                                    let alen = (ax * ax + az * az).sqrt();
                                    if alen < 0.01 {
                                        ax = 0.0;
                                        az = 1.0;
                                    } else {
                                        ax /= alen;
                                        az /= alen;
                                    }
                                    let dist = (diag * 1.05).max(26.0);
                                    let to_pos = V3::new(
                                        center.x + ax * dist,
                                        (center.y + dist * 0.55).max(center.y + 9.0),
                                        center.z + az * dist,
                                    );
                                    let to_cam = Camera::from_look(
                                        to_pos,
                                        center,
                                        cam_local.speed,
                                    );
                                    self.cam_anim = Some(CamAnim {
                                        from_pos: cam_local.pos,
                                        to_pos,
                                        from_yaw: cam_local.yaw,
                                        from_pitch: cam_local.pitch,
                                        to_yaw: to_cam.yaw,
                                        to_pitch: to_cam.pitch,
                                        t: 0.0,
                                        dur: 1.15,
                                    });
                                }
                            }
                        }
                    }
                }
                if !transitioning && self.cam_anim.is_none() {
                    if drag_resp.dragged() {
                        let d = drag_resp.drag_delta();
                        cam_local.yaw -= d.x * 0.0032;
                        cam_local.pitch = (cam_local.pitch - d.y * 0.0032).clamp(-1.35, 1.35);
                    }
                    let (fwd, back, left, right, up, down, scroll_y) = ui.ctx().input(|i| {
                        (
                            i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp),
                            i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown),
                            i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft),
                            i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight),
                            i.key_down(egui::Key::Space) || i.key_down(egui::Key::E),
                            i.key_down(egui::Key::C) || i.key_down(egui::Key::Q),
                            i.smooth_scroll_delta.y,
                        )
                    });
                    cam_local.move_by(dt, fwd, back, left, right, up, down);
                    if scroll_y != 0.0 {
                        let step = scroll_y * 0.06;
                        let d = cam_local.dir();
                        cam_local.pos.x += d.x * step;
                        cam_local.pos.y += d.y * step;
                        cam_local.pos.z += d.z * step;
                        if cam_local.pos.y < 1.2 {
                            cam_local.pos.y = 1.2;
                        }
                    }
                }

                // cinema orbit: slow automatic tour of the skyline
                if !transitioning && self.cinema && self.cam_anim.is_none() {
                    let center = V3::new(0.0, 5.0, 0.0);
                    let p = cam_local.pos;
                    let rx = p.x - center.x;
                    let rz = p.z - center.z;
                    let r = (rx * rx + rz * rz).sqrt().clamp(34.0, 180.0);
                    let ang = rz.atan2(rx) + dt * 0.085;
                    let y = p.y.clamp(16.0, 80.0) + (self.city_clock * 0.22).sin() * 1.2;
                    cam_local.pos =
                        V3::new(center.x + ang.cos() * r, y, center.z + ang.sin() * r);
                    cam_local = Camera::from_look(cam_local.pos, center, cam_local.speed);
                }

                let (cam, hscale) = match self.mode {
                    Mode::City => (cam_local, 1.0),
                    Mode::Entering | Mode::Leaving => (
                        city::transition_camera(
                            self.trans_p,
                            self.trans_from_pos,
                            self.trans_from_target,
                        ),
                        city::height_scale_for_p(self.trans_p),
                    ),
                    Mode::Editor => (cam_local, 1.0),
                };

                if let Some(snap) = &self.snapshot {
                    let painter = ui.painter().clone();
                    let atmo = city::Atmosphere {
                        day_t: self.day_t,
                        time: self.city_clock,
                    };
                    city::render_city(
                        &painter,
                        avail,
                        snap,
                        &cam,
                        hscale,
                        &atmo,
                        self.selected,
                    );
                }

                // minimap (top-right, only when there is room; hidden in cinema/presentation)
                if !transitioning && !self.cinema && !presentation && avail.width() > 560.0 {
                    if let Some(snap) = &self.snapshot {
                        let painter = ui.painter().clone();
                        let mm = egui::Rect::from_min_size(
                            egui::pos2(avail.right() - 168.0, avail.top() + 12.0),
                            egui::vec2(156.0, 116.0),
                        );
                        painter.rect_filled(
                            mm,
                            egui::Rounding::same(8.0),
                            egui::Color32::from_rgba_unmultiplied(10, 13, 22, 210),
                        );
                        painter.rect_stroke(
                            mm,
                            egui::Rounding::same(8.0),
                            egui::Stroke::new(1.0_f32, L::TEAL),
                        );
                        let hw = PAGE_W * city::WORLD_SCALE / 2.0;
                        let hd = PAGE_H * city::WORLD_SCALE / 2.0;
                        let mapx = |wx: f32| {
                            mm.left() + ((wx + 52.0) / 104.0).clamp(0.0, 1.0) * mm.width()
                        };
                        let mapz = |wz: f32| {
                            mm.top() + ((wz + 68.0) / 136.0).clamp(0.0, 1.0) * mm.height()
                        };
                        painter.rect_stroke(
                            egui::Rect::from_two_pos(
                                egui::pos2(mapx(-hw), mapz(-hd)),
                                egui::pos2(mapx(hw), mapz(hd)),
                            ),
                            egui::Rounding::ZERO,
                            egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(110, 225, 255, 150),
                            ),
                        );
                        for b in &snap.buildings {
                            let t = (b.height / 26.0).clamp(0.0, 1.0);
                            let col = egui::Color32::from_rgb(
                                (70.0 + 185.0 * t) as u8,
                                (200.0 - 90.0 * t) as u8,
                                (235.0 - 40.0 * t) as u8,
                            );
                            painter.rect_filled(
                                egui::Rect::from_two_pos(
                                    egui::pos2(mapx(b.minx), mapz(b.minz)),
                                    egui::pos2(mapx(b.maxx), mapz(b.maxz)),
                                ),
                                egui::Rounding::ZERO,
                                col,
                            );
                        }
                        let cp = egui::pos2(mapx(cam.pos.x), mapz(cam.pos.z));
                        let d = cam.dir();
                        let tp = egui::pos2(
                            mapx(cam.pos.x + d.x * 10.0),
                            mapz(cam.pos.z + d.z * 10.0),
                        );
                        painter.line_segment(
                            [cp, tp],
                            egui::Stroke::new(1.5_f32, egui::Color32::WHITE),
                        );
                        painter.circle_filled(cp, 3.0, egui::Color32::WHITE);
                        painter.text(
                            egui::pos2(mm.left() + 6.0, mm.top() + 9.0),
                            egui::Align2::LEFT_CENTER,
                            "CITY MAP",
                            font_bold(9.0),
                            L::TEAL,
                        );
                    }
                }

                if transitioning {
                    // progress bar + hint
                    let painter = ui.painter().clone();
                    let bw = (avail.width() * 0.4).min(460.0);
                    let bx = avail.center().x - bw / 2.0;
                    let by = avail.bottom() - 64.0;
                    painter.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(bw, 8.0)),
                        egui::Rounding::same(4.0),
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 40),
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(bx, by),
                            egui::vec2(bw * self.trans_p, 8.0),
                        ),
                        egui::Rounding::same(4.0),
                        L::TEAL,
                    );
                    painter.text(
                        egui::pos2(avail.center().x, by - 18.0),
                        egui::Align2::CENTER_CENTER,
                        if self.mode == Mode::Entering {
                            "rising the towers…  (ESC to go back)"
                        } else {
                            "flattening the towers back onto the page…  (ESC to return to the city)"
                        },
                        font_bold(13.0),
                        egui::Color32::from_rgba_unmultiplied(210, 240, 255, 230),
                    );
                } else {
                    // crosshair (hidden during the cinema orbit)
                    if !self.cinema && !presentation {
                        let painter = ui.painter().clone();
                        let c = avail.center();
                        let cs = egui::Stroke::new(
                            1.2_f32,
                            egui::Color32::from_rgba_unmultiplied(
                                L::TEAL.r(),
                                L::TEAL.g(),
                                L::TEAL.b(),
                                160,
                            ),
                        );
                        painter.line_segment([egui::pos2(c.x - 10.0, c.y), egui::pos2(c.x - 3.0, c.y)], cs);
                        painter.line_segment([egui::pos2(c.x + 3.0, c.y), egui::pos2(c.x + 10.0, c.y)], cs);
                        painter.line_segment([egui::pos2(c.x, c.y - 10.0), egui::pos2(c.x, c.y - 3.0)], cs);
                        painter.line_segment([egui::pos2(c.x, c.y + 3.0), egui::pos2(c.x, c.y + 10.0)], cs);
                    }

                    // top-left HUD + bottom hint (hidden in presentation mode)
                    if !presentation {
                    egui::Area::new(egui::Id::new("wordman_city_hud"))
                        .order(egui::Order::Foreground)
                        .anchor(egui::Align2::LEFT_TOP, egui::vec2(12.0, 12.0))
                        .show(ui.ctx(), |ui| {
                            let frame = egui::Frame {
                                inner_margin: egui::Margin::same(12.0),
                                outer_margin: egui::Margin::ZERO,
                                rounding: egui::Rounding::same(8.0),
                                shadow: egui::Shadow::default(),
                                fill: egui::Color32::from_rgba_unmultiplied(10, 13, 22, 215),
                                stroke: egui::Stroke::new(
                                    1.0_f32,
                                    egui::Color32::from_rgba_unmultiplied(
                                        L::TEAL.r(),
                                        L::TEAL.g(),
                                        L::TEAL.b(),
                                        150,
                                    ),
                                ),
                                ..Default::default()
                            };
                            frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (tile_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(24.0, 24.0),
                                        egui::Sense::hover(),
                                    );
                                    draw_logo_tile(ui.painter(), tile_rect);
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("CITY VIEW — WORDMAN")
                                            .font(font_bold(12.5))
                                            .color(L::TEAL),
                                    );
                                });
                                if let Some(snap) = &self.snapshot {
                                    ui.label(format!(
                                        "{} buildings · tallest: “{}”",
                                        snap.buildings.len(),
                                        snap.tallest_label()
                                            .map(|(l, h)| format!("{} ({:.0} m)", l, h))
                                            .unwrap_or_else(|| "—".to_string())
                                    ));
                                }
                                ui.label("Text towers rise with their words.\nImages are printed on the facades.");
                                ui.horizontal_wrapped(|ui| {
                                    if bevel_button(ui, "« Back to Editor", 0.0, true)
                                        .clicked()
                                    {
                                        back_clicked = true;
                                    }
                                    if bevel_button(ui, "Reset view", 0.0, false).clicked() {
                                        cam_local = Camera::city_start();
                                    }
                                    if bevel_button(ui, "Export PNG", 0.0, false)
                                        .on_hover_text("Export a clean City View PNG")
                                        .clicked()
                                    {
                                        self.open_file_dialog(FileDialogMode::ExportCityPng);
                                    }
                                    if bevel_button(ui, "Record GIF", 0.0, false)
                                        .on_hover_text("Record a 6-second clean orbit flythrough GIF")
                                        .clicked()
                                    {
                                        let path = default_export_path(
                                            &self.save_path,
                                            "_flythrough.gif",
                                        );
                                        if let Err(err) = self.start_city_recording(
                                            ui.ctx(),
                                            path,
                                            6.0,
                                            5.0,
                                            None,
                                        ) {
                                            self.set_status_notice(err);
                                        }
                                    }
                                });
                                ui.add(
                                    egui::Slider::new(&mut cam_local.speed, 2.0..=80.0)
                                        .text("fly speed"),
                                );
                                ui.separator();
                                if bevel_button(
                                    ui,
                                    if cinema_on {
                                        "Cinema orbit: ON"
                                    } else {
                                        "Cinema orbit"
                                    },
                                    0.0,
                                    cinema_on,
                                )
                                .clicked()
                                {
                                    cinema_toggle = true;
                                }
                                if bevel_button(ui, "Presentation", 0.0, false)
                                    .on_hover_text("Hide HUD clutter (P to exit)")
                                    .clicked()
                                {
                                    presentation_toggle = true;
                                }
                                ui.label(
                                    egui::RichText::new("ATMOSPHERE")
                                        .font(font_bold(10.5))
                                        .color(L::TEAL),
                                );
                                ui.checkbox(&mut day_auto_local, "auto day-night cycle");
                                ui.add(
                                    egui::Slider::new(&mut hour_local, 0.0..=24.0)
                                        .text("hour"),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        city::Atmosphere {
                                            day_t: hour_local / 24.0,
                                            time: 0.0,
                                        }
                                        .clock_label(),
                                    )
                                    .font(font_mono(12.0))
                                    .strong()
                                    .color(L::AMBER),
                                );
                            });
                        });

                    // bottom hint
                    egui::Area::new(egui::Id::new("wordman_city_hint"))
                        .order(egui::Order::Foreground)
                        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -12.0))
                        .show(ui.ctx(), |ui| {
                            let frame = egui::Frame {
                                inner_margin: egui::Margin::same(10.0),
                                outer_margin: egui::Margin::ZERO,
                                rounding: egui::Rounding::same(8.0),
                                shadow: egui::Shadow::default(),
                                fill: egui::Color32::from_rgba_unmultiplied(10, 13, 22, 200),
                                stroke: egui::Stroke::new(
                                    1.0_f32,
                                    egui::Color32::from_rgba_unmultiplied(
                                        L::TEAL.r(),
                                        L::TEAL.g(),
                                        L::TEAL.b(),
                                        120,
                                    ),
                                ),
                                ..Default::default()
                            };
                            frame.show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "Drag = look · WASD = fly · SPACE/E up · C/Q down · wheel = dolly · click = fly to · double-click = edit · ESC = editor",
                                    )
                                    .font(font_ui(11.0))
                                    .color(L::PAPER),
                                );
                            });
                        });
                    }

                    // cinema letterbox
                    if self.cinema {
                        let painter = ui.painter().clone();
                        let bar = (avail.height() * 0.075).max(28.0);
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                avail.min,
                                egui::vec2(avail.width(), bar),
                            ),
                            0.0,
                            egui::Color32::from_rgb(0, 0, 0),
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(avail.left(), avail.bottom() - bar),
                                egui::vec2(avail.width(), bar),
                            ),
                            0.0,
                            egui::Color32::from_rgb(0, 0, 0),
                        );
                        if !self.presentation {
                            painter.text(
                                egui::pos2(avail.left() + 14.0, avail.top() + bar * 0.5),
                                egui::Align2::LEFT_CENTER,
                                "CINEMA ORBIT — drag or press a key to take over",
                                egui::FontId::proportional(11.0),
                                egui::Color32::from_rgba_unmultiplied(160, 220, 245, 210),
                            );
                        }
                    }
                }
            });
        self.camera = cam_local;
        self.day_t = (hour_local / 24.0) % 1.0;
        self.day_auto = day_auto_local;
        if cinema_toggle {
            self.cinema = !self.cinema;
        }
        if presentation_toggle {
            self.presentation = !self.presentation;
        }
        back_clicked
    }

    // ---------------------------------------------------------- MCP server

    fn handle_mcp_request(
        &mut self,
        name: &str,
        arguments: &serde_json::Value,
        ctx: &egui::Context,
    ) -> Result<serde_json::Value, String> {
        match name {
            "get_state" => self.mcp_get_state(),
            "load_document" => self.mcp_load_document(ctx, arguments),
            "add_element" => self.mcp_add_element(ctx, arguments),
            "update_element" => self.mcp_update_element(ctx, arguments),
            "delete_element" => self.mcp_delete_element(arguments),
            "select_element" => self.mcp_select_element(arguments),
            "set_tool" => self.mcp_set_tool(arguments),
            "set_view" => self.mcp_set_view(arguments),
            "set_mode" => self.mcp_set_mode(ctx, arguments),
            "set_atmosphere" => self.mcp_set_atmosphere(arguments),
            "set_snap" => self.mcp_set_snap(arguments),
            "history" => self.mcp_history(arguments),
            "save_document" => self.mcp_save_document(),
            "reset_sample" => self.mcp_reset_sample(ctx),
            "format_text" => self.mcp_format_text(arguments),
            other => Err(format!("unknown WORDMAN tool: {other}")),
        }
    }

    fn mcp_get_state(&self) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let fp = persist::fingerprint(&self.elements);
        let selected_element = self
            .selected
            .and_then(|id| self.elements.iter().find(|e| e.id == id))
            .map(persist::element_to_value);
        let mcp_url = self
            .mcp_addr
            .map(|addr| format!("http://{addr}/mcp"));
        Ok(json!({
            "ok": true,
            "mode": mcp_mode_name(self.mode),
            "selected": self.selected,
            "selected_element": selected_element,
            "tool": mcp_tool_name(self.tool),
            "zoom": self.zoom,
            "zoom_percent": (self.zoom * 100.0).round(),
            "pan": [self.pan.x, self.pan.y],
            "inspector_visible": self.show_props,
            "page": { "width": PAGE_W, "height": PAGE_H },
            "snap": { "enabled": self.snap_enabled, "size": self.snap_size },
            "city": {
                "day_t": self.day_t,
                "hour": self.day_t * 24.0,
                "day_auto": self.day_auto,
                "cinema": self.cinema,
                "camera": {
                    "x": self.camera.pos.x,
                    "y": self.camera.pos.y,
                    "z": self.camera.pos.z,
                    "yaw": self.camera.yaw,
                    "pitch": self.camera.pitch,
                    "speed": self.camera.speed
                }
            },
            "save_path": self.save_path.to_string_lossy(),
            "autosave_pending": fp != self.saved_fp,
            "mcp_url": mcp_url,
            "agent_read_only": self.agent_read_only,
            "agent_confirm_destructive": self.agent_confirm_destructive,
            "element_count": self.elements.len(),
            "elements_summary": self.elements.iter().map(|e| {
                use serde_json::json;
                let kind = match &e.kind {
                    ElementKind::Text { .. } => "text",
                    ElementKind::Image { .. } => "image",
                    ElementKind::Shape { .. } => "shape",
                };
                json!({
                    "id": e.id,
                    "label": e.label(),
                    "kind": kind,
                    "locked": e.locked,
                    "x": e.x,
                    "y": e.y,
                    "w": e.w,
                    "h": e.h
                })
            }).collect::<Vec<_>>(),
            "document": persist::document_to_value(&self.elements)
        }))
    }

    fn mcp_load_document(
        &mut self,
        ctx: &egui::Context,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let document = if let Some(doc) = args.get("document") {
            if !doc.is_object() {
                return Err("'document' must be an object with an elements array".to_string());
            }
            doc.clone()
        } else if let Some(elements) = args.get("elements") {
            json!({ "elements": elements })
        } else {
            return Err("provide a 'document' object or an 'elements' array".to_string());
        };
        let elements = persist::elements_from_value(ctx, document)
            .ok_or_else(|| "invalid document JSON (expected the persisted WORDMAN schema)".to_string())?;
        let save = mcp_bool(args, "save")?.unwrap_or(false);
        self.push_history_now();
        self.elements = elements;
        self.z_generation = self.z_generation.wrapping_add(1);
        self.selected = None;
        self.edit_mode = None;
        self.drop_in = None;
        self.multi_selection.clear();
        self.next_id = self
            .elements
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        self.doc_fp = persist::fingerprint(&self.elements);
        self.doc_changed_at = Instant::now();
        if save {
            self.write_document_to_path(&self.save_path)?;
            self.saved_fp = self.doc_fp;
        }
        Ok(json!({
            "ok": true,
            "loaded": true,
            "element_count": self.elements.len(),
            "saved": save,
            "save_path": self.save_path.to_string_lossy()
        }))
    }

    fn mcp_add_element(
        &mut self,
        ctx: &egui::Context,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let kind_name = args
            .get("type")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "'type' is required (text, image, or shape)".to_string())?
            .to_ascii_lowercase();
        let id = match args.get("id") {
            Some(v) => mcp_u64_value(v, "id")?,
            None => self.next_id,
        };
        if self.elements.iter().any(|e| e.id == id) {
            return Err(format!("element id {id} already exists"));
        }
        let (default_w, default_h) = match kind_name.as_str() {
            "text" => (340.0, 160.0),
            "image" => (380.0, 254.0),
            "shape" => (180.0, 120.0),
            other => return Err(format!("unknown element type '{other}' (use text, image, or shape)")),
        };
        let w = mcp_f32(args, "w")?.unwrap_or(default_w).clamp(56.0, PAGE_W);
        let h = mcp_f32(args, "h")?.unwrap_or(default_h).clamp(38.0, PAGE_H);
        let x = mcp_f32(args, "x")?
            .unwrap_or(((PAGE_W - w) / 2.0).round())
            .clamp(-120.0, PAGE_W - 24.0);
        let y = mcp_f32(args, "y")?
            .unwrap_or(((PAGE_H - h) / 2.0).round())
            .clamp(-80.0, PAGE_H - 24.0);
        let bg_override = mcp_color_arg(args, "bg")?;
        let fg_override = mcp_color_arg(args, "fg")?;
        let locked = mcp_bool(args, "locked")?.unwrap_or(false);

        let el = match kind_name.as_str() {
            "text" => {
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "'text' is required for type=text".to_string())?
                    .to_string();
                let font_size = mcp_f32(args, "font_size")?.unwrap_or(20.0).clamp(4.0, 200.0);
                let font_kind = match args.get("font_kind") {
                    Some(v) => parse_mcp_font_kind(v)?,
                    None => FontKind::Serif,
                };
                let bold = mcp_bool(args, "bold")?.unwrap_or(false);
                let italic = mcp_bool(args, "italic")?.unwrap_or(false);
                let underline = mcp_bool(args, "underline")?.unwrap_or(false);
                let drop_cap = mcp_bool(args, "drop_cap")?.unwrap_or(false);
                let line_height = mcp_f32(args, "line_height")?.unwrap_or(0.0).clamp(0.0, 3.0);
                let letter_spacing =
                    mcp_f32(args, "letter_spacing")?.unwrap_or(0.0).clamp(-1.0, 12.0);
                let align = match args.get("align") {
                    Some(v) => parse_mcp_align(v)?,
                    None => 0,
                };
                let fg = fg_override.unwrap_or(L::INK_TEXT);
                let bg = bg_override.unwrap_or(L::PAPER);
                let mut el = Element::text_box(
                    id, x, y, w, h, bg, fg, text, font_size, font_kind, bold, italic,
                )
                .with_drop_cap(drop_cap)
                .with_lock(locked);
                if let ElementKind::Text {
                    text: et,
                    align: a,
                    underline: u,
                    line_height: lh,
                    letter_spacing: ls,
                    runs: rr,
                    ..
                } = &mut el.kind
                {
                    *a = align;
                    *u = underline;
                    *lh = line_height;
                    *ls = letter_spacing;
                    *rr = match args.get("runs") {
                        Some(v) => parse_mcp_runs(v, et.chars().count())?,
                        None => Vec::new(),
                    };
                }
                el
            }
            "image" => {
                let asset_name = args.get("asset_name").and_then(|v| v.as_str());
                let png_b64 = args.get("png_b64").and_then(|v| v.as_str());
                if asset_name.is_none() && png_b64.is_none() {
                    return Err("image requires 'asset_name' or 'png_b64'".to_string());
                }
                let (name, bytes, tex) =
                    self.mcp_load_image_texture(ctx, asset_name, png_b64)?;
                let frame = match args.get("frame") {
                    Some(v) => parse_mcp_frame(v)?,
                    None => ImageFrame::None,
                };
                let fit = match args.get("fit") {
                    Some(v) => parse_mcp_fit(v)?,
                    None => ImageFit::Contain,
                };
                let crop = match args.get("crop") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(parse_mcp_crop(v)?),
                };
                let mut el =
                    Element::image_box_with_bytes(id, x, y, w, h, name, tex, bytes)
                        .with_frame(frame)
                        .with_fit(fit)
                        .with_crop(crop)
                        .with_lock(locked);
                if let Some(bg) = bg_override {
                    el.bg = bg;
                }
                el
            }
            "shape" => {
                let shape = match args.get("shape") {
                    Some(v) => parse_mcp_shape(v)?,
                    None => ShapeKind::Rect,
                };
                let (default_bg, default_fg, default_label) = match shape {
                    ShapeKind::Star => (L::RED, egui::Color32::WHITE, "WOW!"),
                    ShapeKind::Circle => (L::TEAL_DARK, egui::Color32::WHITE, ""),
                    ShapeKind::Arrow => (L::AMBER, L::INK, ""),
                    ShapeKind::Rect => (L::PAPER, L::INK_TEXT, "New shape"),
                };
                let label = args
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or(default_label)
                    .to_string();
                Element::shape_box(
                    id,
                    x,
                    y,
                    w,
                    h,
                    bg_override.unwrap_or(default_bg),
                    fg_override.unwrap_or(default_fg),
                    shape,
                    label,
                )
                .with_lock(locked)
            }
            _ => unreachable!(),
        };

        self.push_history_now();
        self.next_id = self.next_id.max(id.saturating_add(1));
        let out = persist::element_to_value(&el);
        self.elements.push(el);
        Ok(json!({
            "ok": true,
            "id": id,
            "element": out,
            "element_count": self.elements.len()
        }))
    }

    fn mcp_update_element(
        &mut self,
        ctx: &egui::Context,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let id = match args.get("id") {
            Some(v) => mcp_u64_value(v, "id")?,
            None => return Err("'id' is required".to_string()),
        };
        let idx = self
            .elements
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| format!("no element with id {id}"))?;
        let mut el = self.elements[idx].clone();
        apply_mcp_common(&mut el, args)?;
        let fg_override = mcp_color_arg(args, "fg")?;
        let is_image = matches!(el.kind, ElementKind::Image { .. });
        if is_image && (args.contains_key("asset_name") || args.contains_key("png_b64")) {
            let current_name = match &el.kind {
                ElementKind::Image { asset_name, .. } => asset_name.clone(),
                _ => unreachable!(),
            };
            let png_b64 = args.get("png_b64").and_then(|v| v.as_str());
            let requested_name = args.get("asset_name").and_then(|v| v.as_str());
            let lookup_name = if png_b64.is_some() {
                requested_name
            } else {
                Some(requested_name.unwrap_or(current_name.as_str()))
            };
            let (name, bytes, tex) =
                self.mcp_load_image_texture(ctx, lookup_name, png_b64)?;
            el.texture = Some(tex);
            if let ElementKind::Image {
                asset_name, bytes: slot, ..
            } = &mut el.kind
            {
                *asset_name = name;
                *slot = bytes;
            }
        }
        match &mut el.kind {
            ElementKind::Text {
                text,
                font_size,
                font_kind,
                bold,
                italic,
                fg,
                align,
                underline,
                drop_cap,
                line_height,
                letter_spacing,
                runs,
            } => {
                if let Some(v) = args.get("text") {
                    *text = v
                        .as_str()
                        .ok_or_else(|| "'text' must be a string".to_string())?
                        .to_string();
                }
                if let Some(v) = mcp_f32(args, "font_size")? {
                    *font_size = v.clamp(4.0, 200.0);
                }
                if let Some(v) = mcp_f32(args, "line_height")? {
                    *line_height = v.clamp(0.0, 3.0);
                }
                if let Some(v) = mcp_f32(args, "letter_spacing")? {
                    *letter_spacing = v.clamp(-1.0, 12.0);
                }
                if let Some(v) = args.get("font_kind") {
                    *font_kind = parse_mcp_font_kind(v)?;
                }
                if let Some(v) = mcp_bool(args, "bold")? {
                    *bold = v;
                }
                if let Some(v) = mcp_bool(args, "italic")? {
                    *italic = v;
                }
                if let Some(v) = mcp_bool(args, "underline")? {
                    *underline = v;
                }
                if let Some(v) = mcp_bool(args, "drop_cap")? {
                    *drop_cap = v;
                }
                if let Some(v) = args.get("align") {
                    *align = parse_mcp_align(v)?;
                }
                if let Some(v) = fg_override {
                    *fg = v;
                }
                if let Some(v) = args.get("runs") {
                    *runs = parse_mcp_runs(v, text.chars().count())?;
                }
                normalize_text_runs(runs, text.chars().count());
            }
            ElementKind::Image {
                frame, fit, crop, ..
            } => {
                if fg_override.is_some() {
                    return Err("'fg' is not valid for images; use 'bg'".to_string());
                }
                if let Some(v) = args.get("frame") {
                    *frame = parse_mcp_frame(v)?;
                }
                if let Some(v) = args.get("fit") {
                    *fit = parse_mcp_fit(v)?;
                }
                if let Some(v) = args.get("crop") {
                    *crop = match v {
                        serde_json::Value::Null => None,
                        other => Some(parse_mcp_crop(other)?),
                    };
                }
            }
            ElementKind::Shape { shape, label, fg } => {
                if let Some(v) = args.get("shape") {
                    *shape = parse_mcp_shape(v)?;
                }
                if let Some(v) = args.get("label") {
                    *label = v
                        .as_str()
                        .ok_or_else(|| "'label' must be a string".to_string())?
                        .to_string();
                }
                if let Some(v) = fg_override {
                    *fg = v;
                }
            }
        }
        let pre_fp = persist::fingerprint(&self.elements);
        let pre_doc = self.elements.clone();
        let out = persist::element_to_value(&el);
        self.elements[idx] = el;
        let changed = persist::fingerprint(&self.elements) != pre_fp;
        if changed {
            self.commit_history(pre_doc);
        }
        Ok(json!({ "ok": true, "changed": changed, "element": out }))
    }

    fn mcp_delete_element(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let id = match args.get("id") {
            Some(v) => mcp_u64_value(v, "id")?,
            None => return Err("'id' is required".to_string()),
        };
        let idx = self
            .elements
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| format!("no element with id {id}"))?;
        self.push_history_now();
        self.elements.remove(idx);
        if self.selected == Some(id) {
            self.selected = None;
        }
        if self.edit_mode == Some(id) {
            self.edit_mode = None;
        }
        Ok(json!({
            "ok": true,
            "deleted": id,
            "element_count": self.elements.len()
        }))
    }

    fn mcp_select_element(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let id = if let Some(v) = args.get("id") {
            match v {
                serde_json::Value::Null => None,
                other => Some(mcp_u64_value(other, "id")?),
            }
        } else if let Some(label) = args.get("label").and_then(|v| v.as_str()) {
            let wanted = label.trim().to_ascii_lowercase();
            let matches: Vec<u64> = self
                .elements
                .iter()
                .filter(|e| e.label().to_ascii_lowercase().contains(&wanted))
                .map(|e| e.id)
                .collect();
            match matches.as_slice() {
                [one] => Some(*one),
                [] => return Err(format!("no element label matches '{label}'")),
                _ => {
                    return Err(format!(
                        "label '{label}' matches multiple elements: {:?}; use an id",
                        matches
                    ))
                }
            }
        } else {
            return Err("'id' (integer or null) or 'label' is required".to_string());
        };
        if let Some(id) = id {
            if !self.elements.iter().any(|e| e.id == id) {
                return Err(format!("no element with id {id}"));
            }
            self.selected = Some(id);
            self.tool = Tool::Select;
            self.multi_selection = vec![id];
        } else {
            self.selected = None;
            self.multi_selection.clear();
        }
        Ok(json!({ "ok": true, "selected": self.selected }))
    }

    fn mcp_set_tool(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let name = args
            .get("tool")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "'tool' is required".to_string())?
            .to_ascii_lowercase();
        self.tool = match name.as_str() {
            "select" => Tool::Select,
            "text" => Tool::Text,
            "image" => Tool::Image,
            "hand" => Tool::Hand,
            other => return Err(format!("unknown tool '{other}' (use select, text, image, or hand)")),
        };
        Ok(json!({ "ok": true, "tool": mcp_tool_name(self.tool) }))
    }

    fn mcp_set_view(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "'action' is required (fit, actual, center, zoom)".to_string())?
            .to_ascii_lowercase();
        match action.as_str() {
            "fit" => {
                self.fit_page();
                self.user_zoomed = false;
            }
            "actual" => {
                self.mcp_zoom_centered(1.0, egui::pos2(PAGE_W / 2.0, PAGE_H / 2.0));
            }
            "center" => {
                self.mcp_center_doc(egui::pos2(PAGE_W / 2.0, PAGE_H / 2.0));
            }
            "zoom" => {
                let pct = mcp_f32(args, "zoom_percent")?
                    .ok_or_else(|| "'zoom_percent' is required for action=zoom".to_string())?;
                let new_zoom = (pct / 100.0).clamp(0.15, 2.5);
                let center_doc = if self.last_avail.width() > 1.0
                    && self.last_page_rect.width() > 1.0
                {
                    let avail_center = self.last_avail.center();
                    egui::pos2(
                        (avail_center.x - self.last_page_rect.min.x) / self.zoom.max(0.01),
                        (avail_center.y - self.last_page_rect.min.y) / self.zoom.max(0.01),
                    )
                } else {
                    egui::pos2(PAGE_W / 2.0, PAGE_H / 2.0)
                };
                self.mcp_zoom_centered(new_zoom, center_doc);
            }
            other => return Err(format!("unknown view action '{other}'")),
        }
        Ok(json!({
            "ok": true,
            "zoom": self.zoom,
            "zoom_percent": (self.zoom * 100.0).round(),
            "pan": [self.pan.x, self.pan.y]
        }))
    }

    fn mcp_zoom_centered(&mut self, new_zoom: f32, doc_center: egui::Pos2) {
        self.zoom = new_zoom.clamp(0.15, 2.5);
        self.user_zoomed = true;
        if self.last_avail.width() > 1.0 && self.last_avail.height() > 1.0 {
            let local_center = self.last_avail.center() - self.last_avail.min;
            self.pan = egui::vec2(
                local_center.x - doc_center.x * self.zoom,
                local_center.y - doc_center.y * self.zoom,
            );
        }
    }

    fn mcp_center_doc(&mut self, doc_center: egui::Pos2) {
        if self.last_avail.width() > 1.0 && self.last_avail.height() > 1.0 {
            let local_center = self.last_avail.center() - self.last_avail.min;
            self.pan = egui::vec2(
                local_center.x - doc_center.x * self.zoom,
                local_center.y - doc_center.y * self.zoom,
            );
        }
    }

    fn mcp_set_mode(
        &mut self,
        ctx: &egui::Context,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let target = args
            .get("mode")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "'mode' is required (editor or city)".to_string())?
            .to_ascii_lowercase();
        match target.as_str() {
            "city" => match self.mode {
                Mode::Editor => self.enter_city(ctx),
                Mode::Leaving => self.mode = Mode::Entering,
                Mode::Entering | Mode::City => {}
            },
            "editor" => match self.mode {
                Mode::City => self.start_leaving(),
                Mode::Entering => self.mode = Mode::Leaving,
                Mode::Leaving | Mode::Editor => {}
            },
            other => return Err(format!("unknown mode '{other}' (use editor or city)")),
        }
        Ok(json!({
            "ok": true,
            "mode": mcp_mode_name(self.mode),
            "target": target,
            "transitioning": matches!(self.mode, Mode::Entering | Mode::Leaving)
        }))
    }

    fn mcp_set_atmosphere(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        if let Some(day_t) = mcp_f32(args, "day_t")? {
            self.day_t = day_t.rem_euclid(1.0);
        } else if let Some(hour) = mcp_f32(args, "hour")? {
            self.day_t = hour.rem_euclid(24.0) / 24.0;
        }
        if let Some(v) = mcp_bool(args, "day_auto")? {
            self.day_auto = v;
        }
        if let Some(v) = mcp_bool(args, "cinema")? {
            self.cinema = v;
        }
        Ok(json!({
            "ok": true,
            "day_t": self.day_t,
            "hour": self.day_t * 24.0,
            "day_auto": self.day_auto,
            "cinema": self.cinema
        }))
    }

    fn mcp_set_snap(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        if let Some(v) = mcp_bool(args, "enabled")? {
            self.snap_enabled = v;
        }
        if let Some(size) = mcp_f32(args, "size")? {
            if !matches!(size, 4.0 | 8.0 | 16.0) {
                return Err("snap size must be 4, 8, or 16".to_string());
            }
            self.snap_size = size;
        }
        Ok(json!({
            "ok": true,
            "enabled": self.snap_enabled,
            "size": self.snap_size
        }))
    }

    fn mcp_history(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "'action' is required (undo or redo)".to_string())?
            .to_ascii_lowercase();
        match action.as_str() {
            "undo" => self.do_undo(),
            "redo" => self.do_redo(),
            other => return Err(format!("unknown history action '{other}'")),
        }
        Ok(json!({
            "ok": true,
            "action": action,
            "element_count": self.elements.len(),
            "selected": self.selected,
            "undo_depth": self.undo_stack.len(),
            "redo_depth": self.redo_stack.len()
        }))
    }

    fn mcp_save_document(&mut self) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let path = self.save_path.clone();
        self.write_document_to_path(&path)?;
        self.saved_fp = persist::fingerprint(&self.elements);
        self.doc_fp = self.saved_fp;
        self.add_recent_path(&path);
        Ok(json!({
            "ok": true,
            "saved": true,
            "path": path.to_string_lossy(),
            "element_count": self.elements.len()
        }))
    }

    fn mcp_reset_sample(&mut self, ctx: &egui::Context) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let mut next_id = self.next_id;
        let mut tex_counter = self.tex_counter;
        let elements = sample::sample_document(ctx, &mut next_id, &mut tex_counter);
        self.push_history_now();
        self.elements = elements;
        self.z_generation = self.z_generation.wrapping_add(1);
        self.next_id = next_id;
        self.tex_counter = tex_counter;
        self.selected = None;
        self.edit_mode = None;
        self.drop_in = None;
        self.multi_selection.clear();
        Ok(json!({
            "ok": true,
            "reset": true,
            "element_count": self.elements.len()
        }))
    }

    fn mcp_format_text(
        &mut self,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let args = mcp_args(arguments)?;
        let id = match args.get("id") {
            Some(v) => mcp_u64_value(v, "id")?,
            None => return Err("'id' is required".to_string()),
        };
        let idx = self
            .elements
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| format!("no element with id {id}"))?;
        let mut el = self.elements[idx].clone();
        let (char_count, runs) = match &mut el.kind {
            ElementKind::Text { text, runs, .. } => (text.chars().count(), runs),
            _ => return Err("format_text requires a Text element".to_string()),
        };
        let start = args.get("start").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let end = args
            .get("end")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize)
            .unwrap_or(char_count);
        let start = start.min(char_count);
        let end = end.min(char_count);
        if start >= end {
            return Err(format!(
                "invalid character range {start}..{end} for text with {char_count} chars"
            ));
        }
        let clear = args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
        let patch = TextRunPatch {
            bold: mcp_bool(args, "bold")?,
            italic: mcp_bool(args, "italic")?,
            underline: mcp_bool(args, "underline")?,
            fg: mcp_color_arg(args, "fg")?,
            font_kind: match args.get("font_kind") {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => Some(parse_mcp_font_kind(v)?),
            },
            font_size: mcp_f32(args, "font_size")?.map(|v| v.clamp(4.0, 200.0)),
        };
        let has_style = patch.bold.is_some()
            || patch.italic.is_some()
            || patch.underline.is_some()
            || patch.fg.is_some()
            || patch.font_kind.is_some()
            || patch.font_size.is_some();
        if !clear && !has_style {
            return Err("provide at least one style field or clear: true".to_string());
        }
        if clear {
            clear_text_run_range(runs, start, end);
        }
        if has_style {
            apply_text_run_patch(runs, start, end, &patch);
        }
        normalize_text_runs(runs, char_count);
        let pre_fp = persist::fingerprint(&self.elements);
        let pre_doc = self.elements.clone();
        let out = persist::element_to_value(&el);
        self.elements[idx] = el;
        let changed = persist::fingerprint(&self.elements) != pre_fp;
        if changed {
            self.commit_history(pre_doc);
        }
        Ok(json!({
            "ok": true,
            "changed": changed,
            "range": [start, end],
            "runs": out["kind"]["Text"]["runs"],
            "element": out
        }))
    }

    fn mcp_load_image_texture(
        &mut self,
        ctx: &egui::Context,
        asset_name: Option<&str>,
        png_b64: Option<&str>,
    ) -> Result<(String, Option<Arc<[u8]>>, egui::TextureHandle), String> {
        if let Some(b64) = png_b64 {
            let bytes = assets::b64_decode(b64)
                .ok_or_else(|| "invalid base64 in 'png_b64'".to_string())?;
            let image = assets::decode_image(&bytes)
                .ok_or_else(|| "could not decode image bytes from 'png_b64'".to_string())?;
            let name = asset_name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or("dropped_image.png")
                .to_string();
            self.tex_counter += 1;
            let tex = ctx.load_texture(
                format!("mcp-{}-{}", name, self.tex_counter),
                image,
                egui::TextureOptions::LINEAR,
            );
            return Ok((
                name,
                Some(Arc::from(bytes.into_boxed_slice())),
                tex,
            ));
        }
        let name = asset_name
            .ok_or_else(|| "image requires 'asset_name' or 'png_b64'".to_string())?;
        let idx = assets::BUILTIN_NAMES
            .iter()
            .position(|n| *n == name)
            .ok_or_else(|| {
                format!(
                    "unknown built-in image '{name}'. Built-ins: {}",
                    assets::BUILTIN_NAMES.join(", ")
                )
            })?;
        let asset = assets::builtin_asset(idx);
        self.tex_counter += 1;
        let tex = ctx.load_texture(
            format!("mcp-{}-{}", asset.name, self.tex_counter),
            asset.image,
            egui::TextureOptions::LINEAR,
        );
        Ok((asset.name.to_string(), None, tex))
    }

    // ------------------------------------------------------- file workflow

    fn document_title(&self) -> String {
        self.save_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "untitled.wordman".to_string())
    }

    fn document_dirty(&self) -> bool {
        persist::fingerprint(&self.elements) != self.saved_fp
    }

    fn set_status_notice(&mut self, message: impl Into<String>) {
        self.status_notice = Some((message.into(), Instant::now()));
    }

    fn write_document_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
            }
        }
        if path.exists() {
            let _ = std::fs::copy(path, backup_path_for(path));
        }
        persist::save_document_to(path, &self.elements)
            .map_err(|e| format!("could not save {}: {e}", path.display()))
    }

    fn save_current_document(&mut self) -> Result<(), String> {
        self.flush_inspector_history_now();
        let path = self.save_path.clone();
        self.write_document_to_path(&path)?;
        self.saved_fp = persist::fingerprint(&self.elements);
        self.doc_fp = self.saved_fp;
        self.add_recent_path(&path);
        self.set_status_notice(format!("Saved {}", path.display()));
        Ok(())
    }

    fn add_recent_path(&mut self, path: &std::path::Path) {
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent_files.retain(|p| p != &full);
        self.recent_files.insert(0, full);
        self.recent_files.truncate(12);
        save_recent_files(&self.recent_files);
    }

    fn load_document_path(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let elements = persist::load_document_from(path, ctx)
            .ok_or_else(|| format!("could not load a WORDMAN document from {}", path.display()))?;
        self.elements = elements;
        self.z_generation = self.z_generation.wrapping_add(1);
        self.selected = None;
        self.edit_mode = None;
        self.multi_selection.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo = None;
        self.inspector_history_pending = None;
        self.drop_in = None;
        self.next_id = self
            .elements
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        self.save_path = path.to_path_buf();
        self.saved_fp = persist::fingerprint(&self.elements);
        self.doc_fp = self.saved_fp;
        self.doc_changed_at = Instant::now();
        self.add_recent_path(path);
        self.set_status_notice(format!("Opened {}", path.display()));
        ctx.request_repaint();
        Ok(())
    }

    fn new_document(&mut self, ctx: &egui::Context) {
        self.elements.clear();
        self.z_generation = self.z_generation.wrapping_add(1);
        self.selected = None;
        self.edit_mode = None;
        self.multi_selection.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo = None;
        self.inspector_history_pending = None;
        self.drop_in = None;
        self.next_id = 1;
        self.save_path = std::path::PathBuf::from("untitled.wordman");
        self.doc_fp = persist::fingerprint(&self.elements);
        self.saved_fp = self.doc_fp;
        self.doc_changed_at = Instant::now();
        self.set_status_notice("New document");
        ctx.request_repaint();
    }

    fn load_backup(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let backup = backup_path_for(&self.save_path);
        let elements = persist::load_document_from(&backup, ctx)
            .ok_or_else(|| format!("no readable backup at {}", backup.display()))?;
        self.push_history_now();
        self.elements = elements;
        self.z_generation = self.z_generation.wrapping_add(1);
        self.selected = None;
        self.edit_mode = None;
        self.multi_selection.clear();
        self.drop_in = None;
        self.next_id = self
            .elements
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        self.set_status_notice(format!("Recovered backup {}", backup.display()));
        ctx.request_repaint();
        Ok(())
    }

    fn import_markdown_text(&mut self, ctx: &egui::Context, content: &str) {
        let paragraphs: Vec<&str> = content
            .split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let mut els: Vec<Element> = Vec::new();
        if !paragraphs.is_empty() {
            let mut font_size = 16.0_f32;
            loop {
                els.clear();
                let mut next_id = self.next_id;
                let mut y = 80.0_f32;
                let x = L::col_x(1);
                let w = L::span_w(10);
                let hpad = 2.0 * L::typo::TEXT_PAD;
                for paragraph in &paragraphs {
                    let job = text_job(
                        paragraph,
                        font_size,
                        FontKind::Serif,
                        false,
                        false,
                        false,
                        L::INK_TEXT,
                        0,
                        false,
                        0.0,
                        0.0,
                        w - hpad,
                        1.0,
                    );
                    let galley = ctx.fonts(|f| f.layout_job(job));
                    let h = (galley.rect.height() + hpad + 8.0).ceil();
                    let id = next_id;
                    next_id += 1;
                    els.push(Element::text_box(
                        id,
                        x,
                        y,
                        w,
                        h,
                        L::PAPER,
                        L::INK_TEXT,
                        *paragraph,
                        font_size,
                        FontKind::Serif,
                        false,
                        false,
                    ));
                    y += h + 16.0;
                    if y > PAGE_H - L::MARGIN {
                        break;
                    }
                }
                if y <= PAGE_H - L::MARGIN || font_size <= 10.0 {
                    break;
                }
                font_size -= 1.0;
            }
        }
        self.push_history_now();
        self.elements = els;
        self.z_generation = self.z_generation.wrapping_add(1);
        self.next_id = self
            .elements
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(self.next_id);
        self.selected = None;
        self.edit_mode = None;
        self.multi_selection.clear();
        self.drop_in = None;
        self.set_status_notice(format!("Imported {} Markdown paragraphs", paragraphs.len()));
        ctx.request_repaint();
    }

    fn export_markdown_to(&self, path: &std::path::Path) -> Result<(), String> {
        let mut texts: Vec<(&f32, &f32, &str)> = self
            .elements
            .iter()
            .filter_map(|el| match &el.kind {
                ElementKind::Text { text, .. } => Some((&el.y, &el.x, text.as_str())),
                _ => None,
            })
            .collect();
        texts.sort_by(|a, b| {
            a.0.partial_cmp(b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        let body = texts
            .iter()
            .map(|(_, _, text)| text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
            }
        }
        std::fs::write(path, format!("{body}\n"))
            .map_err(|e| format!("could not write {}: {e}", path.display()))
    }

    fn open_file_dialog(&mut self, mode: FileDialogMode) {
        let base = self
            .save_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
        let dir = if base.is_dir() {
            base
        } else {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        };
        let stem = self
            .save_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "front_page".to_string());
        let filename = match mode {
            FileDialogMode::OpenDocument => String::new(),
            FileDialogMode::SaveDocumentAs => self.document_title(),
            FileDialogMode::ImportMarkdown => String::new(),
            FileDialogMode::ExportMarkdown => format!("{stem}.md"),
            FileDialogMode::ExportPagePng => format!("{stem}.png"),
            FileDialogMode::ExportPagePdf => format!("{stem}.pdf"),
            FileDialogMode::ExportCityPng => format!("{stem}_city.png"),
            FileDialogMode::ReplaceImage(_) => String::new(),
        };
        let dir_input = dir.display().to_string();
        self.file_dialog = Some(FileDialog {
            mode,
            dir,
            dir_input,
            filename,
            error: None,
        });
    }

    fn show_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        let title = match dialog.mode {
            FileDialogMode::OpenDocument => "Open document",
            FileDialogMode::SaveDocumentAs => "Save document as",
            FileDialogMode::ImportMarkdown => "Import Markdown",
            FileDialogMode::ExportMarkdown => "Export Markdown",
            FileDialogMode::ExportPagePng => "Export page as PNG",
            FileDialogMode::ExportPagePdf => "Export page as PDF",
            FileDialogMode::ExportCityPng => "Export City View PNG",
            FileDialogMode::ReplaceImage(_) => "Replace image from file",
        };
        let action_label = match dialog.mode {
            FileDialogMode::OpenDocument | FileDialogMode::ImportMarkdown => "Open",
            FileDialogMode::SaveDocumentAs => "Save",
            FileDialogMode::ReplaceImage(_) => "Replace",
            _ => "Export",
        };
        let mut submitted = false;
        let mut cancelled = false;
        let mut navigate: Option<std::path::PathBuf> = None;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Folder");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut dialog.dir_input)
                            .desired_width(320.0),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        navigate = Some(std::path::PathBuf::from(dialog.dir_input.trim()));
                    }
                    if bevel_button(ui, "Go", 40.0, false).clicked() {
                        navigate = Some(std::path::PathBuf::from(dialog.dir_input.trim()));
                    }
                    if bevel_button(ui, "Up", 40.0, false).clicked() {
                        let mut p = dialog.dir.clone();
                        p.pop();
                        navigate = Some(p);
                    }
                    if bevel_button(ui, "CWD", 46.0, false).clicked() {
                        if let Ok(cwd) = std::env::current_dir() {
                            navigate = Some(cwd);
                        }
                    }
                });
                if let Some(dir) = navigate.take() {
                    if dir.is_dir() {
                        dialog.dir = dir;
                        dialog.dir_input = dialog.dir.display().to_string();
                        dialog.error = None;
                    } else {
                        dialog.error = Some("That folder does not exist.".to_string());
                    }
                }
                ui.separator();
                let mut entries: Vec<(String, bool, std::path::PathBuf)> = std::fs::read_dir(&dialog.dir)
                    .ok()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let path = e.path();
                        let name = e.file_name().to_string_lossy().into_owned();
                        let is_dir = path.is_dir();
                        if is_dir || file_dialog_allows(dialog.mode, &name) {
                            Some((name, is_dir, path))
                        } else {
                            None
                        }
                    })
                    .collect();
                entries.sort_by(|a, b| {
                    b.1.cmp(&a.1)
                        .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
                });
                egui::ScrollArea::vertical()
                    .max_height(230.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if entries.is_empty() {
                            ui.label(
                                egui::RichText::new("No matching files in this folder.")
                                    .color(L::MUTED),
                            );
                        }
                        for (name, is_dir, path) in entries {
                            let label = if is_dir {
                                format!("[dir]  {name}")
                            } else {
                                name.clone()
                            };
                            let selected = !is_dir && dialog.filename == name;
                            if ui.selectable_label(selected, label).clicked() {
                                if is_dir {
                                    navigate = Some(path);
                                } else {
                                    dialog.filename = name;
                                }
                            }
                        }
                    });
                if let Some(dir) = navigate.take() {
                    if dir.is_dir() {
                        dialog.dir = dir;
                        dialog.dir_input = dialog.dir.display().to_string();
                        dialog.error = None;
                        ui.ctx().request_repaint();
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("File");
                    ui.add(
                        egui::TextEdit::singleline(&mut dialog.filename).desired_width(390.0),
                    );
                });
                if let Some(err) = &dialog.error {
                    ui.label(egui::RichText::new(err).color(L::RED));
                }
                ui.horizontal(|ui| {
                    if bevel_button(ui, action_label, 82.0, true).clicked() {
                        submitted = true;
                    }
                    if bevel_button(ui, "Cancel", 68.0, false).clicked() {
                        cancelled = true;
                    }
                });
            });
        if cancelled {
            self.file_dialog = None;
            return;
        }
        if submitted {
            match self.submit_file_dialog(ctx, &dialog) {
                Ok(true) => {}
                Ok(false) => self.file_dialog = Some(dialog),
                Err(err) => {
                    dialog.error = Some(err);
                    self.file_dialog = Some(dialog);
                }
            }
        } else {
            self.file_dialog = Some(dialog);
        }
    }

    fn submit_file_dialog(
        &mut self,
        ctx: &egui::Context,
        dialog: &FileDialog,
    ) -> Result<bool, String> {
        let name = dialog.filename.trim();
        if name.is_empty() {
            return Err("Enter a file name or pick one from the list.".to_string());
        }
        let typed = std::path::Path::new(name);
        let path = if typed.is_absolute() {
            typed.to_path_buf()
        } else {
            dialog.dir.join(typed)
        };
        match dialog.mode {
            FileDialogMode::OpenDocument => {
                self.load_document_path(ctx, &path)?;
            }
            FileDialogMode::SaveDocumentAs => {
                self.flush_inspector_history_now();
                self.write_document_to_path(&path)?;
                self.save_path = path.clone();
                self.saved_fp = persist::fingerprint(&self.elements);
                self.doc_fp = self.saved_fp;
                self.add_recent_path(&path);
                self.set_status_notice(format!("Saved {}", path.display()));
            }
            FileDialogMode::ImportMarkdown => {
                let content = std::fs::read_to_string(&path)
                    .map_err(|e| format!("could not read {}: {e}", path.display()))?;
                self.import_markdown_text(ctx, &content);
            }
            FileDialogMode::ExportMarkdown => {
                self.export_markdown_to(&path)?;
                self.set_status_notice(format!("Exported {}", path.display()));
            }
            FileDialogMode::ExportPagePng => {
                self.start_page_export(ctx, ExportKind::PagePng, path, None)?;
            }
            FileDialogMode::ExportPagePdf => {
                self.start_page_export(ctx, ExportKind::PagePdf, path, None)?;
            }
            FileDialogMode::ExportCityPng => {
                self.start_city_export(ctx, path, None)?;
            }
            FileDialogMode::ReplaceImage(id) => {
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("could not read {}: {e}", path.display()))?;
                let image = assets::decode_image(&bytes)
                    .ok_or_else(|| "unsupported image file".to_string())?;
                let idx = self
                    .elements
                    .iter()
                    .position(|e| e.id == id)
                    .ok_or_else(|| format!("no element with id {id}"))?;
                if !matches!(self.elements[idx].kind, ElementKind::Image { .. }) {
                    return Err("selected element is not an image".to_string());
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "dropped_image.png".to_string());
                self.tex_counter += 1;
                let tex = ctx.load_texture(
                    format!("mcp-{}-{}", name, self.tex_counter),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                let pre_fp = persist::fingerprint(&self.elements);
                let pre_doc = self.elements.clone();
                self.elements[idx].texture = Some(tex);
                if let ElementKind::Image {
                    asset_name, bytes: slot, ..
                } = &mut self.elements[idx].kind
                {
                    *asset_name = name;
                    *slot = Some(Arc::from(bytes.into_boxed_slice()));
                }
                if persist::fingerprint(&self.elements) != pre_fp {
                    self.commit_history(pre_doc);
                }
                self.set_status_notice("Image replaced");
            }
        }
        Ok(true)
    }

    // ------------------------------------------------------------ export

    fn start_page_export(
        &mut self,
        ctx: &egui::Context,
        kind: ExportKind,
        path: std::path::PathBuf,
        mut reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
    ) -> Result<(), String> {
        let validation = (|| -> Result<Vec<(u32, u32, u32, u32)>, String> {
            if self.export_job.is_some() || self.screenshot_reply.is_some() {
                return Err("an export or screenshot is already in progress".to_string());
            }
            if self.mode != Mode::Editor {
                return Err("switch to Editor mode before exporting the page".to_string());
            }
            if self.last_avail.width() < 32.0 || self.last_avail.height() < 32.0 {
                return Err("the canvas is not ready for export yet".to_string());
            }
            let tile_w = (self.last_avail.width().floor() as u32).max(32);
            let tile_h = (self.last_avail.height().floor() as u32).max(32);
            let mut tiles = Vec::new();
            let mut y = 0u32;
            while y < PAGE_H as u32 {
                let th = tile_h.min(PAGE_H as u32 - y);
                let mut x = 0u32;
                while x < PAGE_W as u32 {
                    let tw = tile_w.min(PAGE_W as u32 - x);
                    tiles.push((x, y, tw, th));
                    x += tile_w;
                }
                y += tile_h;
            }
            if tiles.len() > 96 {
                return Err("window is too small for a tiled page export (max 96 tiles)".to_string());
            }
            Ok(tiles)
        })();
        let tiles = match validation {
            Ok(tiles) => tiles,
            Err(err) => {
                if let Some(r) = reply.take() {
                    let _ = r.send(Err(err.clone()));
                }
                return Err(err);
            }
        };
        let first = tiles[0];
        self.flush_inspector_history_now();
        let job = ExportJob {
            kind,
            path,
            tiles,
            tile_idx: 0,
            image: Some(image::RgbaImage::new(PAGE_W as u32, PAGE_H as u32)),
            phase: ExportPhase::Request,
            orig_zoom: self.zoom,
            orig_pan: self.pan,
            orig_user_zoomed: self.user_zoomed,
            orig_selected: self.selected,
            orig_edit_mode: self.edit_mode,
            orig_drop_in: self.drop_in,
            orig_presentation: self.presentation,
            reply,
        };
        self.export_job = Some(job);
        self.selected = None;
        self.edit_mode = None;
        self.multi_selection.clear();
        self.drop_in = None;
        self.hover_id = None;
        self.user_zoomed = true;
        self.zoom = 1.0;
        self.pan = egui::vec2(-(first.0 as f32), -(first.1 as f32));
        ctx.request_repaint();
        Ok(())
    }

    fn start_city_export(
        &mut self,
        ctx: &egui::Context,
        path: std::path::PathBuf,
        mut reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
    ) -> Result<(), String> {
        let validation = (|| -> Result<(), String> {
            if self.export_job.is_some() || self.screenshot_reply.is_some() {
                return Err("an export or screenshot is already in progress".to_string());
            }
            if self.mode != Mode::City {
                return Err("wait until City View is active (mode == city) before exporting it".to_string());
            }
            Ok(())
        })();
        if let Err(err) = validation {
            if let Some(r) = reply.take() {
                let _ = r.send(Err(err.clone()));
            }
            return Err(err);
        }
        let job = ExportJob {
            kind: ExportKind::CityPng,
            path,
            tiles: Vec::new(),
            tile_idx: 0,
            image: None,
            phase: ExportPhase::Request,
            orig_zoom: self.zoom,
            orig_pan: self.pan,
            orig_user_zoomed: self.user_zoomed,
            orig_selected: self.selected,
            orig_edit_mode: self.edit_mode,
            orig_drop_in: self.drop_in,
            orig_presentation: self.presentation,
            reply,
        };
        self.export_job = Some(job);
        self.presentation = true;
        ctx.request_repaint();
        Ok(())
    }

    fn start_city_recording(
        &mut self,
        ctx: &egui::Context,
        path: std::path::PathBuf,
        duration: f32,
        fps: f32,
        mut reply: Option<std::sync::mpsc::SyncSender<Result<serde_json::Value, String>>>,
    ) -> Result<(), String> {
        let validation = (|| -> Result<(), String> {
            if self.city_recording.is_some() {
                return Err("a City flythrough recording is already in progress".to_string());
            }
            if self.export_job.is_some() || self.screenshot_reply.is_some() {
                return Err("an export or screenshot is already in progress".to_string());
            }
            if self.mode != Mode::City {
                return Err("wait until City View is active (mode == city) before recording a flythrough".to_string());
            }
            Ok(())
        })();
        if let Err(err) = validation {
            if let Some(r) = reply.take() {
                let _ = r.send(Err(err.clone()));
            }
            return Err(err);
        }
        let duration = duration.clamp(2.0, 15.0);
        let fps = fps.clamp(2.0, 12.0);
        let interval = 1.0 / fps;
        let max_frames = ((duration * fps).round() as usize).max(2);
        let rec = CityRecording {
            path,
            duration,
            interval,
            max_frames,
            elapsed: 0.0,
            next_capture: 0.0,
            waiting: false,
            frames: Vec::new(),
            orig_camera: self.camera,
            orig_cinema: self.cinema,
            orig_presentation: self.presentation,
            reply,
        };
        self.city_recording = Some(rec);
        self.cam_anim = None;
        self.camera = Camera::city_start();
        self.cinema = true;
        self.presentation = true;
        self.pending_edit = None;
        ctx.request_repaint();
        Ok(())
    }

    fn tick_city_recording(&mut self, ctx: &egui::Context) {
        let Some(rec) = self.city_recording.as_mut() else {
            return;
        };
        rec.elapsed += self.last_dt;
        if !rec.waiting && rec.frames.len() < rec.max_frames && rec.elapsed >= rec.next_capture {
            rec.waiting = true;
            rec.next_capture = rec.elapsed + rec.interval;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }

    fn finish_city_recording(&mut self, rec: CityRecording) {
        use serde_json::json;
        self.camera = rec.orig_camera;
        self.cinema = rec.orig_cinema;
        self.presentation = rec.orig_presentation;
        self.cam_anim = None;
        let fps = 1.0 / rec.interval.max(0.01);
        let result = export::save_gif(&rec.path, &rec.frames, fps);
        let path = rec.path.clone();
        match &result {
            Ok((w, h)) => {
                self.set_status_notice(format!(
                    "Exported flythrough ({} frames, {}x{}, {:.0} fps) to {}",
                    rec.frames.len(),
                    w,
                    h,
                    fps,
                    path.display()
                ));
            }
            Err(err) => self.set_status_notice(err.clone()),
        }
        if let Some(reply) = rec.reply {
            let _ = reply.send(result.map(|(w, h)| {
                json!({
                    "ok": true,
                    "path": path,
                    "format": "gif",
                    "width": w,
                    "height": h,
                    "frames": rec.frames.len(),
                    "fps": fps,
                    "duration": rec.duration
                })
            }));
        }
    }

    fn request_export_screenshot(&mut self, ctx: &egui::Context) {
        let request = self
            .export_job
            .as_ref()
            .map(|j| j.phase == ExportPhase::Request)
            .unwrap_or(false);
        if request {
            if let Some(job) = &mut self.export_job {
                job.phase = ExportPhase::Waiting;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            ctx.request_repaint();
        }
    }

    fn restore_export_originals(&mut self, job: &ExportJob) {
        self.zoom = job.orig_zoom;
        self.pan = job.orig_pan;
        self.user_zoomed = job.orig_user_zoomed;
        self.selected = job.orig_selected;
        self.edit_mode = job.orig_edit_mode;
        self.drop_in = job.orig_drop_in;
        self.presentation = job.orig_presentation;
        self.multi_selection = job.orig_selected.into_iter().collect();
        self.fit_avail = self.last_avail;
    }

    fn handle_screenshot_event(&mut self, ctx: &egui::Context, image: &Arc<egui::ColorImage>) {
        if self.city_recording.is_some() {
            let mut rec = self.city_recording.take().unwrap();
            if rec.waiting {
                rec.waiting = false;
                let frame = color_image_to_thumbnail(image, 720);
                rec.frames.push(frame);
                if rec.frames.len() >= rec.max_frames {
                    self.finish_city_recording(rec);
                } else {
                    self.city_recording = Some(rec);
                }
            } else {
                self.city_recording = Some(rec);
            }
            ctx.request_repaint();
            return;
        }
        if self.export_job.is_some() {
            let mut job = self.export_job.take().unwrap();
            match job.kind {
                ExportKind::CityPng => {
                    let (w, h, rgba) = color_image_to_rgba(image);
                    let result = export::save_rgba_png(&job.path, w, h, &rgba);
                    let path = job.path.clone();
                    self.restore_export_originals(&job);
                    match &result {
                        Ok(()) => self.set_status_notice(format!("Exported {}", path.display())),
                        Err(err) => self.set_status_notice(err.clone()),
                    }
                    if let Some(reply) = job.reply {
                        let _ = reply.send(result.map(|_| {
                            serde_json::json!({
                                "ok": true,
                                "path": path,
                                "format": "png",
                                "width": w,
                                "height": h,
                                "mode": "city"
                            })
                        }));
                    }
                    ctx.request_repaint();
                    return;
                }
                ExportKind::PagePng | ExportKind::PagePdf => {
                    let tile = job.tiles[job.tile_idx];
                    let crop = egui::Rect::from_min_size(
                        self.last_avail.min,
                        egui::vec2(tile.2 as f32, tile.3 as f32),
                    );
                    if let Some(dst) = job.image.as_mut() {
                        copy_screenshot_crop(image, ctx.screen_rect(), crop, dst, tile.0, tile.1, tile.2, tile.3);
                    }
                    job.tile_idx += 1;
                    if job.tile_idx >= job.tiles.len() {
                        let img = job.image.take().unwrap();
                        let (w, h) = img.dimensions();
                        let rgba = img.into_raw();
                        let result = match job.kind {
                            ExportKind::PagePng => export::save_rgba_png(&job.path, w, h, &rgba),
                            ExportKind::PagePdf => export::save_rgba_pdf(&job.path, w, h, &rgba),
                            ExportKind::CityPng => unreachable!(),
                        };
                        let path = job.path.clone();
                        self.restore_export_originals(&job);
                        match &result {
                            Ok(()) => self.set_status_notice(format!("Exported {}", path.display())),
                            Err(err) => self.set_status_notice(err.clone()),
                        }
                        if let Some(reply) = job.reply {
                            let fmt = if job.kind == ExportKind::PagePdf { "pdf" } else { "png" };
                            let _ = reply.send(result.map(|_| {
                                serde_json::json!({
                                    "ok": true,
                                    "path": path,
                                    "format": fmt,
                                    "width": w,
                                    "height": h,
                                    "mode": "editor"
                                })
                            }));
                        }
                    } else {
                        let next = job.tiles[job.tile_idx];
                        self.zoom = 1.0;
                        self.pan = egui::vec2(-(next.0 as f32), -(next.1 as f32));
                        self.user_zoomed = true;
                        job.phase = ExportPhase::Request;
                        self.export_job = Some(job);
                    }
                    ctx.request_repaint();
                    return;
                }
            }
        }

        if let Some(reply) = self.screenshot_reply.take() {
            let (w, h, rgba) = color_image_to_rgba(image);
            let result = export::rgba_png_bytes(w, h, &rgba).map(|png| {
                serde_json::json!({
                    "mcp_image": {
                        "mimeType": "image/png",
                        "data": assets::b64_encode(&png)
                    },
                    "summary": format!("WORDMAN screenshot {w}x{h}"),
                    "width": w,
                    "height": h
                })
            }).map_err(|e| format!("screenshot encode failed: {e}"));
            let _ = reply.send(result);
            ctx.request_repaint();
        }
    }

    // ----------------------------------------------------- close confirm UI

    fn show_close_confirm(&mut self, ctx: &egui::Context) {
        if !self.show_close_confirm {
            return;
        }
        let mut close = false;
        let mut save_and_close = false;
        let mut cancel = false;
        let mut error: Option<String> = None;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.label(format!(
                    "“{}” has unsaved changes. Save before closing?",
                    self.document_title()
                ));
                if let Some(err) = &self.status_notice {
                    if err.1.elapsed().as_secs_f32() < 5.0 && err.0.contains("save") {
                        ui.label(egui::RichText::new(&err.0).color(L::RED));
                    }
                }
                ui.horizontal(|ui| {
                    if bevel_button(ui, "Save & close", 0.0, true).clicked() {
                        save_and_close = true;
                    }
                    if bevel_button(ui, "Discard & close", 0.0, false).clicked() {
                        close = true;
                    }
                    if bevel_button(ui, "Cancel", 0.0, false).clicked() {
                        cancel = true;
                    }
                });
            });
        if save_and_close {
            match self.save_current_document() {
                Ok(()) => close = true,
                Err(err) => error = Some(err),
            }
        }
        if let Some(err) = error {
            self.set_status_notice(err);
        } else if close {
            self.show_close_confirm = false;
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancel {
            self.show_close_confirm = false;
        }
    }

}

fn backup_path_for(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    std::path::PathBuf::from(name)
}

fn default_export_path(save_path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let stem = save_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "front_page".to_string());
    let filename = format!("{stem}{suffix}");
    match save_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(filename),
        _ => std::path::PathBuf::from(filename),
    }
}

fn recent_store_path() -> std::path::PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home)
            .join(".config")
            .join("wordman")
            .join("recent.json")
    } else {
        std::path::PathBuf::from(".wordman_recent.json")
    }
}

fn load_recent_files() -> Vec<std::path::PathBuf> {
    std::fs::read_to_string(recent_store_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .map(|paths| paths.into_iter().map(std::path::PathBuf::from).collect())
        .unwrap_or_default()
}

fn save_recent_files(paths: &[std::path::PathBuf]) {
    let path = recent_store_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let strings: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&strings) {
        let _ = std::fs::write(path, json);
    }
}

fn file_dialog_allows(mode: FileDialogMode, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    match mode {
        FileDialogMode::OpenDocument => {
            lower.ends_with(".json") || lower.ends_with(".wordman")
        }
        FileDialogMode::ImportMarkdown => {
            lower.ends_with(".md")
                || lower.ends_with(".markdown")
                || lower.ends_with(".txt")
        }
        FileDialogMode::ReplaceImage(_) => {
            lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".webp")
                || lower.ends_with(".bmp")
                || lower.ends_with(".gif")
        }
        _ => true,
    }
}

fn color_image_to_rgba(image: &egui::ColorImage) -> (u32, u32, Vec<u8>) {
    let w = image.size[0] as u32;
    let h = image.size[1] as u32;
    let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
    for px in &image.pixels {
        let [r, g, b, a] = px.to_srgba_unmultiplied();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    (w, h, rgba)
}

fn color_image_to_thumbnail(
    image: &egui::ColorImage,
    max_width: u32,
) -> image::RgbaImage {
    let (w, h, rgba) = color_image_to_rgba(image);
    let base = image::RgbaImage::from_raw(w, h, rgba)
        .unwrap_or_else(|| image::RgbaImage::new(w.max(1), h.max(1)));
    if w > max_width && max_width > 0 {
        let nh = ((h as f32 * max_width as f32 / w.max(1) as f32).round() as u32).max(1);
        image::imageops::resize(&base, max_width, nh, image::imageops::FilterType::Triangle)
    } else {
        base
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_screenshot_crop(
    image: &egui::ColorImage,
    logical_screen: egui::Rect,
    crop: egui::Rect,
    dst: &mut image::RgbaImage,
    dst_x: u32,
    dst_y: u32,
    tile_w: u32,
    tile_h: u32,
) {
    let iw = image.size[0];
    let ih = image.size[1];
    if iw == 0 || ih == 0 {
        return;
    }
    let sx = iw as f32 / logical_screen.width().max(1.0);
    let sy = ih as f32 / logical_screen.height().max(1.0);
    for dy in 0..tile_h {
        for dx in 0..tile_w {
            let lx = crop.min.x + dx as f32 + 0.5;
            let ly = crop.min.y + dy as f32 + 0.5;
            let px = (((lx - logical_screen.min.x) * sx).floor() as isize)
                .clamp(0, iw as isize - 1) as usize;
            let py = (((ly - logical_screen.min.y) * sy).floor() as isize)
                .clamp(0, ih as isize - 1) as usize;
            let rgba = image.pixels[py * iw + px].to_srgba_unmultiplied();
            if dst_x + dx < dst.width() && dst_y + dy < dst.height() {
                dst.put_pixel(dst_x + dx, dst_y + dy, image::Rgba(rgba));
            }
        }
    }
}

fn mcp_args(
    arguments: &serde_json::Value,
) -> Result<&serde_json::Map<String, serde_json::Value>, String> {
    if arguments.is_null() {
        return Err("tool arguments must be an object".to_string());
    }
    arguments
        .as_object()
        .ok_or_else(|| "tool arguments must be an object".to_string())
}

fn mcp_f32(
    args: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<f32>, String> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .map(|v| Some(v as f32))
            .ok_or_else(|| format!("'{key}' must be a number")),
    }
}

fn mcp_bool(
    args: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("'{key}' must be a boolean")),
    }
}

fn mcp_u64_value(value: &serde_json::Value, key: &str) -> Result<u64, String> {
    value
        .as_u64()
        .ok_or_else(|| format!("'{key}' must be a non-negative integer"))
}

fn mcp_color_arg(
    args: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<egui::Color32>, String> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => parse_mcp_color(value).map(Some),
    }
}

fn parse_mcp_color(value: &serde_json::Value) -> Result<egui::Color32, String> {
    if let Some(text) = value.as_str() {
        let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
        let byte = |i: usize| -> Result<u8, String> {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .map_err(|_| format!("invalid hex color '{text}'"))
        };
        return match hex.len() {
            6 => Ok(egui::Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?)),
            8 => Ok(egui::Color32::from_rgba_unmultiplied(
                byte(0)?,
                byte(2)?,
                byte(4)?,
                byte(6)?,
            )),
            _ => Err(format!(
                "invalid color '{text}' (use #RRGGBB, #RRGGBBAA, or [r,g,b(,a)])"
            )),
        };
    }
    if let Some(values) = value.as_array() {
        if values.len() != 3 && values.len() != 4 {
            return Err("color arrays must have 3 or 4 components (0..255)".to_string());
        }
        let mut channels = [255u8; 4];
        for (i, item) in values.iter().enumerate() {
            let n = item
                .as_u64()
                .filter(|n| *n <= 255)
                .ok_or_else(|| "color components must be integers in 0..=255".to_string())?;
            channels[i] = n as u8;
        }
        return Ok(egui::Color32::from_rgba_unmultiplied(
            channels[0], channels[1], channels[2], channels[3],
        ));
    }
    Err("color must be a hex string or a 3/4-component array".to_string())
}

fn parse_mcp_crop(value: &serde_json::Value) -> Result<[f32; 4], String> {
    let arr = value
        .as_array()
        .ok_or_else(|| "'crop' must be [u0,v0,u1,v1] with values in 0..1".to_string())?;
    if arr.len() != 4 {
        return Err("'crop' must have exactly 4 values [u0,v0,u1,v1]".to_string());
    }
    let mut v = [0.0f32; 4];
    for (i, item) in arr.iter().enumerate() {
        let n = item
            .as_f64()
            .ok_or_else(|| "'crop' values must be numbers".to_string())? as f32;
        if !n.is_finite() || !(0.0..=1.0).contains(&n) {
            return Err("'crop' values must be in 0..1".to_string());
        }
        v[i] = n;
    }
    if v[0] >= v[2] - 0.01 || v[1] >= v[3] - 0.01 {
        return Err("'crop' must satisfy u0 < u1 and v0 < v1".to_string());
    }
    Ok(v)
}

fn parse_mcp_runs(
    value: &serde_json::Value,
    char_count: usize,
) -> Result<Vec<TextRun>, String> {
    let values = value
        .as_array()
        .ok_or_else(|| "'runs' must be an array of run objects".to_string())?;
    let mut runs = Vec::new();
    for (idx, item) in values.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("runs[{idx}] must be an object"))?;
        let start = obj
            .get("start")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("runs[{idx}].start must be an integer"))? as usize;
        let end = obj
            .get("end")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("runs[{idx}].end must be an integer"))? as usize;
        if start >= char_count {
            continue;
        }
        let end = end.min(char_count);
        if start >= end {
            continue;
        }
        let opt_bool = |key: &str| -> Result<Option<bool>, String> {
            match obj.get(key) {
                None | Some(serde_json::Value::Null) => Ok(None),
                Some(v) => v
                    .as_bool()
                    .map(Some)
                    .ok_or_else(|| format!("runs[{idx}].{key} must be a boolean")),
            }
        };
        let run = TextRun {
            start,
            end,
            bold: opt_bool("bold")?,
            italic: opt_bool("italic")?,
            underline: opt_bool("underline")?,
            fg: match obj.get("fg") {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => Some(parse_mcp_color(v)?),
            },
            font_kind: match obj.get("font_kind") {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => Some(parse_mcp_font_kind(v)?),
            },
            font_size: match obj.get("font_size") {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => Some(
                    v.as_f64()
                        .ok_or_else(|| format!("runs[{idx}].font_size must be a number"))?
                        as f32,
                ),
            },
        };
        if !run.is_empty_style() {
            runs.push(run);
        }
    }
    normalize_text_runs(&mut runs, char_count);
    Ok(runs)
}

fn parse_mcp_font_kind(value: &serde_json::Value) -> Result<FontKind, String> {
    let text = value
        .as_str()
        .ok_or_else(|| "'font_kind' must be Sans, Serif, or Mono".to_string())?
        .to_ascii_lowercase();
    match text.as_str() {
        "sans" | "grotesk" | "space grotesk" => Ok(FontKind::Sans),
        "serif" | "baskerville" | "libre baskerville" => Ok(FontKind::Serif),
        "mono" | "monospace" | "jetbrains mono" => Ok(FontKind::Mono),
        other => Err(format!(
            "unknown font_kind '{other}' (use Sans, Serif, or Mono)"
        )),
    }
}

fn parse_mcp_align(value: &serde_json::Value) -> Result<u8, String> {
    if let Some(n) = value.as_u64() {
        return match n {
            0..=2 => Ok(n as u8),
            _ => Err("'align' must be left/center/right or 0/1/2".to_string()),
        };
    }
    if let Some(text) = value.as_str() {
        return match text.to_ascii_lowercase().as_str() {
            "left" | "0" => Ok(0),
            "center" | "centre" | "1" => Ok(1),
            "right" | "2" => Ok(2),
            other => Err(format!("unknown align '{other}'")),
        };
    }
    Err("'align' must be left/center/right or 0/1/2".to_string())
}

fn parse_mcp_frame(value: &serde_json::Value) -> Result<ImageFrame, String> {
    if let Some(n) = value.as_u64() {
        return match n {
            0..=3 => Ok(ImageFrame::from_u8(n as u8)),
            _ => Err("'frame' must be 0..3 or none/ink/polaroid/tape".to_string()),
        };
    }
    let text = value
        .as_str()
        .ok_or_else(|| "'frame' must be a string or number".to_string())?
        .to_ascii_lowercase();
    match text.as_str() {
        "none" | "0" => Ok(ImageFrame::None),
        "ink" | "ink border" | "1" => Ok(ImageFrame::Ink),
        "polaroid" | "2" => Ok(ImageFrame::Polaroid),
        "tape" | "tape corners" | "halftone-tape" | "3" => Ok(ImageFrame::Tape),
        other => Err(format!("unknown image frame '{other}'")),
    }
}

fn parse_mcp_fit(value: &serde_json::Value) -> Result<ImageFit, String> {
    if let Some(n) = value.as_u64() {
        return match n {
            0..=2 => Ok(ImageFit::from_u8(n as u8)),
            _ => Err("'fit' must be 0..2 or contain/cover/stretch".to_string()),
        };
    }
    let text = value
        .as_str()
        .ok_or_else(|| "'fit' must be a string or number".to_string())?
        .to_ascii_lowercase();
    match text.as_str() {
        "contain" | "0" => Ok(ImageFit::Contain),
        "cover" | "1" => Ok(ImageFit::Cover),
        "stretch" | "fill" | "2" => Ok(ImageFit::Stretch),
        other => Err(format!("unknown image fit '{other}'")),
    }
}

fn parse_mcp_shape(value: &serde_json::Value) -> Result<ShapeKind, String> {
    let text = value
        .as_str()
        .ok_or_else(|| "'shape' must be star, circle, arrow, or rect".to_string())?
        .to_ascii_lowercase();
    match text.as_str() {
        "star" | "starburst" => Ok(ShapeKind::Star),
        "circle" | "badge" => Ok(ShapeKind::Circle),
        "arrow" => Ok(ShapeKind::Arrow),
        "rect" | "card" | "rectangle" => Ok(ShapeKind::Rect),
        other => Err(format!(
            "unknown shape '{other}' (use star, circle, arrow, or rect)"
        )),
    }
}

fn apply_mcp_common(
    el: &mut Element,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    if let Some(v) = mcp_f32(args, "x")? {
        el.x = v.clamp(-120.0, PAGE_W - 24.0);
    }
    if let Some(v) = mcp_f32(args, "y")? {
        el.y = v.clamp(-80.0, PAGE_H - 24.0);
    }
    if let Some(v) = mcp_f32(args, "w")? {
        el.w = v.clamp(56.0, PAGE_W);
    }
    if let Some(v) = mcp_f32(args, "h")? {
        el.h = v.clamp(38.0, PAGE_H);
    }
    if let Some(v) = mcp_color_arg(args, "bg")? {
        el.bg = v;
    }
    if let Some(v) = mcp_bool(args, "locked")? {
        el.locked = v;
    }
    Ok(())
}

fn mcp_mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Editor => "editor",
        Mode::Entering => "entering",
        Mode::City => "city",
        Mode::Leaving => "leaving",
    }
}

fn mcp_tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Select => "select",
        Tool::Text => "text",
        Tool::Image => "image",
        Tool::Hand => "hand",
    }
}

/// Insert actions shared by the wide toolbar's Insert menu and the narrow
/// overflow menu.
fn menu_section(ui: &mut egui::Ui, title: &str) {
    ui.separator();
    ui.label(
        egui::RichText::new(title)
            .font(font_bold(9.5))
            .color(L::TEAL),
    );
}

fn insert_menu(ui: &mut egui::Ui, act: &mut ToolbarAct) {
    if ui.button("+ Text box").clicked() {
        *act = ToolbarAct::AddTextCenter;
        ui.close_menu();
    }
    menu_section(ui, "IMAGES");
    for (i, name) in assets::BUILTIN_NAMES.iter().enumerate() {
        if ui.button(*name).clicked() {
            *act = ToolbarAct::AddImage(i);
            ui.close_menu();
        }
    }
    ui.label(
        egui::RichText::new("…or drop a PNG/JPG file onto the page")
            .small()
            .color(L::DIM),
    );
    menu_section(ui, "SHAPES");
    for (i, s) in ShapeKind::ALL.iter().enumerate() {
        let nm = match s {
            ShapeKind::Star => "Starburst",
            ShapeKind::Circle => "Circle badge",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::Rect => "Card",
        };
        if ui.button(nm).clicked() {
            *act = ToolbarAct::AddShape(i);
            ui.close_menu();
        }
    }
    menu_section(ui, "PRESETS");
    for (i, name) in sample::PRESET_NAMES.iter().enumerate() {
        if ui.button(*name).clicked() {
            *act = ToolbarAct::Preset(i);
            ui.close_menu();
        }
    }
}

fn file_menu(
    ui: &mut egui::Ui,
    act: &mut ToolbarAct,
    recent: &[std::path::PathBuf],
) {
    if ui.button("New").clicked() {
        *act = ToolbarAct::NewDocument;
        ui.close_menu();
    }
    if ui.button("Open…").clicked() {
        *act = ToolbarAct::OpenDialog;
        ui.close_menu();
    }
    if ui.button("Save").clicked() {
        *act = ToolbarAct::Save;
        ui.close_menu();
    }
    if ui.button("Save As…").clicked() {
        *act = ToolbarAct::SaveAsDialog;
        ui.close_menu();
    }
    if ui.button("Recover backup").clicked() {
        *act = ToolbarAct::RecoverBackup;
        ui.close_menu();
    }
    if !recent.is_empty() {
        menu_section(ui, "RECENT");
        for path in recent.iter().take(4) {
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            if ui
                .button(label)
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                *act = ToolbarAct::OpenRecent(path.clone());
                ui.close_menu();
            }
        }
    }
    menu_section(ui, "TEMPLATES");
    for (i, name) in sample::TEMPLATE_NAMES.iter().enumerate() {
        if ui.button(*name).clicked() {
            *act = ToolbarAct::Template(i);
            ui.close_menu();
        }
    }
    menu_section(ui, "THEME");
    for (i, name) in sample::THEME_NAMES.iter().enumerate() {
        if ui.button(*name).clicked() {
            *act = ToolbarAct::Theme(i);
            ui.close_menu();
        }
    }
    menu_section(ui, "IMPORT / EXPORT");
    if ui.button("Import Markdown…").clicked() {
        *act = ToolbarAct::ImportMarkdown;
        ui.close_menu();
    }
    if ui.button("Export Markdown…").clicked() {
        *act = ToolbarAct::ExportMarkdown;
        ui.close_menu();
    }
    if ui.button("Export page PNG…").clicked() {
        *act = ToolbarAct::ExportPagePng;
        ui.close_menu();
    }
    if ui.button("Export page PDF…").clicked() {
        *act = ToolbarAct::ExportPagePdf;
        ui.close_menu();
    }
    if ui.button("Export City PNG").clicked() {
        *act = ToolbarAct::ExportCityPng;
        ui.close_menu();
    }
}

/// Secondary controls collapsed into the "More" menu on narrow windows.
fn secondary_menu(
    ui: &mut egui::Ui,
    act: &mut ToolbarAct,
    show_props: &mut bool,
    recent: &[std::path::PathBuf],
) {
    egui::ScrollArea::vertical()
        .max_height(520.0)
        .show(ui, |ui| {
            file_menu(ui, act, recent);
            menu_section(ui, "INSERT");
            insert_menu(ui, act);
            menu_section(ui, "VIEW & HISTORY");
            if ui.button("Fit page").clicked() {
                *act = ToolbarAct::Fit;
                ui.close_menu();
            }
            if ui.button("100%").clicked() {
                *act = ToolbarAct::ActualSize;
                ui.close_menu();
            }
            if ui.button("Undo").clicked() {
                *act = ToolbarAct::Undo;
                ui.close_menu();
            }
            if ui.button("Redo").clicked() {
                *act = ToolbarAct::Redo;
                ui.close_menu();
            }
            if ui.button("Save now").clicked() {
                *act = ToolbarAct::Save;
                ui.close_menu();
            }
            if ui.button("Reset sample").clicked() {
                *act = ToolbarAct::ResetSample;
                ui.close_menu();
            }
            ui.checkbox(show_props, "Inspector");
        });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.last_dt = now.duration_since(self.last_instant).as_secs_f32().clamp(0.0, 0.1);
        self.last_instant = now;
        self.flush_inspector_history_if_idle(ctx);

        // Screenshot replies arrive as egui input events on a later frame.
        let shots: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
                .collect()
        });
        for image in shots {
            self.handle_screenshot_event(ctx, &image);
        }

        // Serve any agent/MCP tool calls before building this frame so their
        // effects are visible immediately.
        let pending_mcp: Vec<mcp::Request> = self.mcp_rx.try_iter().collect();
        for request in pending_mcp {
            let mcp::Request {
                name,
                arguments,
                reply,
            } = request;
            self.agent_activity = Some((name.clone(), Instant::now()));
            let read_only = self.agent_read_only
                && !matches!(
                    name.as_str(),
                    "get_state"
                        | "screenshot"
                        | "export_page"
                        | "export_city"
                        | "export_flythrough"
                );
            let destructive = matches!(
                name.as_str(),
                "delete_element" | "load_document" | "reset_sample" | "save_document"
            );
            let needs_confirm = self.agent_confirm_destructive
                && destructive
                && arguments.get("confirm").and_then(|v| v.as_bool()) != Some(true);
            if read_only {
                let _ = reply.send(Err("WORDMAN agent control is read-only right now (toggle it off in the inspector's AGENT CONTROL section).".to_string()));
                continue;
            }
            if needs_confirm {
                let _ = reply.send(Err("This is a destructive action and confirmation is enabled. Repeat the call with {\"confirm\": true} to proceed.".to_string()));
                continue;
            }
            match name.as_str() {
                "screenshot" => {
                    if self.export_job.is_some() || self.screenshot_reply.is_some() {
                        let _ = reply.send(Err("an export or screenshot is already in progress".to_string()));
                    } else {
                        self.screenshot_reply = Some(reply);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                        ctx.request_repaint();
                    }
                }
                "export_page" => {
                    let parsed = (|| -> Result<(ExportKind, std::path::PathBuf), String> {
                        let args = mcp_args(&arguments)?;
                        let format = args
                            .get("format")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "'format' is required (png or pdf)".to_string())?
                            .to_ascii_lowercase();
                        let (kind, suffix) = match format.as_str() {
                            "png" => (ExportKind::PagePng, ".png"),
                            "pdf" => (ExportKind::PagePdf, ".pdf"),
                            other => return Err(format!("unknown export format '{other}' (use png or pdf)")),
                        };
                        let path = args
                            .get("path")
                            .and_then(|v| v.as_str())
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(|| default_export_path(&self.save_path, suffix));
                        Ok((kind, path))
                    })();
                    match parsed {
                        Ok((kind, path)) => {
                            let _ = self.start_page_export(ctx, kind, path, Some(reply));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err));
                        }
                    }
                }
                "export_city" => {
                    let parsed = (|| -> Result<std::path::PathBuf, String> {
                        let args = mcp_args(&arguments)?;
                        Ok(args
                            .get("path")
                            .and_then(|v| v.as_str())
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(|| default_export_path(&self.save_path, "_city.png")))
                    })();
                    match parsed {
                        Ok(path) => {
                            let _ = self.start_city_export(ctx, path, Some(reply));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err));
                        }
                    }
                }
                "export_flythrough" => {
                    let parsed = (|| -> Result<(std::path::PathBuf, f32, f32), String> {
                        let args = mcp_args(&arguments)?;
                        let path = args
                            .get("path")
                            .and_then(|v| v.as_str())
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(|| default_export_path(&self.save_path, "_flythrough.gif"));
                        let duration = mcp_f32(args, "duration")?.unwrap_or(6.0);
                        let fps = mcp_f32(args, "fps")?.unwrap_or(5.0);
                        Ok((path, duration, fps))
                    })();
                    match parsed {
                        Ok((path, duration, fps)) => {
                            let _ = self.start_city_recording(ctx, path, duration, fps, Some(reply));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err));
                        }
                    }
                }
                _ => {
                    let result = self.handle_mcp_request(&name, &arguments, ctx);
                    let _ = reply.send(result);
                    ctx.request_repaint();
                }
            }
        }

        // Ask before closing with unsaved changes.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            let dirty = persist::fingerprint(&self.elements) != self.saved_fp;
            if dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.show_close_confirm = true;
            } else {
                self.allow_close = true;
            }
        }

        // A live window resize cancels any in-flight launch drop-in.
        let screen_size = ctx.screen_rect().size();
        if let Some(prev) = self.last_window_size {
            if (prev - screen_size).length() > 1.0 {
                self.drop_in = None;
            }
        }
        self.last_window_size = Some(screen_size);

        // advance transitions
        match self.mode {
            Mode::Entering => {
                self.trans_p += self.last_dt / 1.6;
                if self.trans_p >= 1.0 {
                    self.trans_p = 1.0;
                    self.camera = city::transition_camera(
                        1.0,
                        self.trans_from_pos,
                        self.trans_from_target,
                    );
                    self.mode = Mode::City;
                }
            }
            Mode::Leaving => {
                self.trans_p -= self.last_dt / 1.4;
                if self.trans_p <= 0.0 {
                    self.trans_p = 0.0;
                    self.mode = Mode::Editor;
                    // "edit on page": a building double-clicked in City View
                    if let Some(id) = self.pending_edit.take() {
                        if self.elements.iter().any(|e| e.id == id) {
                            self.selected = Some(id);
                        }
                    }
                }
            }
            _ => {}
        }

        // city atmosphere clock (runs whenever the city is on screen)
        if self.mode != Mode::Editor {
            self.city_clock += self.last_dt;
            if self.day_auto {
                self.day_t = (self.day_t + self.last_dt / 110.0) % 1.0;
            }
        }

        // micro-animations
        if self.hover_id.is_some() {
            self.hover_t = (self.hover_t + self.last_dt / L::motion::HOVER_SECS).min(1.0);
        } else {
            self.hover_t = (self.hover_t - self.last_dt / L::motion::HOVER_SECS).max(0.0);
        }
        if self.sel_anim_id != self.selected {
            self.sel_anim_id = self.selected;
            self.sel_anim_t = 0.0;
        }
        if self.selected.is_some() {
            self.sel_anim_t = (self.sel_anim_t + self.last_dt / L::motion::HOVER_SECS).min(1.0);
        }
        let snap_target = if self.snap_enabled { 1.0 } else { 0.0 };
        self.snap_fade +=
            (snap_target - self.snap_fade) * (self.last_dt / 0.2).clamp(0.0, 1.0);
        if self.mode == Mode::Editor {
            if let Some(t) = self.drop_in {
                let nt = t + self.last_dt;
                self.drop_in = if nt > L::motion::DROP_DUR + L::motion::DROP_SPAN {
                    None
                } else {
                    Some(nt)
                };
            }
        }

        // ESC toggles between editor and city from any state
        // (first press stops text editing instead). Don't trigger it while a
        // menu/popup or modal dialog is open.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !ctx.memory(|m| m.any_popup_open())
            && self.file_dialog.is_none()
            && !self.show_close_confirm
            && self.export_job.is_none()
            && self.city_recording.is_none()
        {
            if self.edit_mode.is_some() {
                self.edit_mode = None;
            } else {
                match self.mode {
                    Mode::Editor => self.enter_city(ctx),
                    Mode::City => self.start_leaving(),
                    Mode::Entering => self.mode = Mode::Leaving,
                    Mode::Leaving => self.mode = Mode::Entering,
                }
            }
        }

        let mut tact = ToolbarAct::None;
        let show_chrome = !matches!(self.mode, Mode::City);

        if show_chrome {
            // keyboard shortcuts (editor only; not while a text field has
            // focus — compare against the exact id of the last focused edit)
            if self.mode == Mode::Editor {
                let focused_id = ctx.memory(|m| m.focused());
                let editing_text = focused_id.is_some() && focused_id == self.text_edit_id;
                {
                    let (ctrl, shift, z, y, del, dk, s_key, f_key) = ctx.input(|i| {
                        (
                            i.modifiers.ctrl,
                            i.modifiers.shift,
                            i.key_pressed(egui::Key::Z),
                            i.key_pressed(egui::Key::Y),
                            i.key_pressed(egui::Key::Delete),
                            i.key_pressed(egui::Key::D),
                            i.key_pressed(egui::Key::S),
                            i.key_pressed(egui::Key::F),
                        )
                    });
                    if ctrl && dk {
                        self.flush_inspector_history_now();
                        self.duplicate_selected();
                    } else if del && !editing_text {
                        self.flush_inspector_history_now();
                        self.delete_selected();
                    } else if ctrl && shift && z {
                        self.flush_inspector_history_now();
                        self.do_redo();
                    } else if ctrl && z {
                        self.flush_inspector_history_now();
                        self.do_undo();
                    } else if ctrl && y {
                        self.flush_inspector_history_now();
                        self.do_redo();
                    } else if ctrl && s_key {
                        self.flush_inspector_history_now();
                        self.save_current_document().ok();
                    } else if f_key && !ctrl && !editing_text {
                        self.fit_page();
                        self.user_zoomed = false;
                    }
                }

                // tool hotkeys
                if !editing_text {
                    let (ctrl2, v, t, im, h) = ctx.input(|i| {
                        (
                            i.modifiers.ctrl,
                            i.key_pressed(egui::Key::V),
                            i.key_pressed(egui::Key::T),
                            i.key_pressed(egui::Key::I),
                            i.key_pressed(egui::Key::H),
                        )
                    });
                    if !ctrl2 {
                        if v {
                            self.tool = Tool::Select;
                        } else if t {
                            self.tool = Tool::Text;
                        } else if im {
                            self.tool = Tool::Image;
                        } else if h {
                            self.tool = Tool::Hand;
                        }
                    }
                }

                // arrow-key nudge for the selection (Shift = coarse 10 px)
                if !editing_text && self.selected.is_some() {
                    let (al, ar, au, ad, shift2) = ctx.input(|i| {
                        (
                            i.key_down(egui::Key::ArrowLeft),
                            i.key_down(egui::Key::ArrowRight),
                            i.key_down(egui::Key::ArrowUp),
                            i.key_down(egui::Key::ArrowDown),
                            i.modifiers.shift,
                        )
                    });
                    let mut dx = 0.0f32;
                    let mut dy = 0.0f32;
                    if al {
                        dx -= 1.0;
                    }
                    if ar {
                        dx += 1.0;
                    }
                    if au {
                        dy -= 1.0;
                    }
                    if ad {
                        dy += 1.0;
                    }
                    if dx != 0.0 || dy != 0.0 {
                        // one undo entry per nudge "burst" (a > 0.5 s pause
                        // starts a new one), so held keys don't flood the stack
                        let fresh_burst = self
                            .nudge_at
                            .map(|t| t.elapsed().as_secs_f32() > 0.5)
                            .unwrap_or(true);
                        if fresh_burst {
                            self.push_history_now();
                        }
                        self.nudge_at = Some(Instant::now());
                        let step = if shift2 { 10.0 } else { 1.0 };
                        let mut ids = self.multi_selection.clone();
                        if let Some(sel) = self.selected {
                            if !ids.contains(&sel) {
                                ids.push(sel);
                            }
                        }
                        for el in self.elements.iter_mut() {
                            if ids.contains(&el.id) && !el.locked {
                                el.x = (el.x + dx * step).clamp(-120.0, PAGE_W - 24.0);
                                el.y = (el.y + dy * step).clamp(-80.0, PAGE_H - 24.0);
                                if self.snap_enabled {
                                    el.x = (el.x / self.snap_size).round() * self.snap_size;
                                    el.y = (el.y / self.snap_size).round() * self.snap_size;
                                }
                            }
                        }
                    }
                }

                self.handle_dropped_files(ctx);
            }

            tact = self.top_bar(ctx);
            if self.mode == Mode::Editor {
                self.tool_rail(ctx);
                self.status_bar(ctx);
            }
        }

        // central panel
        if self.mode == Mode::Editor {
            self.sync_multi_selection();
            if self.show_props {
                self.inspector(ctx);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(L::INK))
                .show(ctx, |ui| {
                    self.editor_page(ui);
                });

            // debounced autosave to the current document path
            let fp = persist::fingerprint(&self.elements);
            if fp != self.doc_fp {
                self.doc_fp = fp;
                self.doc_changed_at = Instant::now();
            }
            if fp != self.saved_fp && self.doc_changed_at.elapsed().as_millis() > 1200 {
                let path = self.save_path.clone();
                match self.write_document_to_path(&path) {
                    Ok(()) => {
                        eprintln!("wordman: autosaved {}", path.display());
                        self.saved_fp = fp;
                        self.add_recent_path(&path);
                    }
                    Err(e) => eprintln!("wordman: autosave failed: {e}"),
                }
            }
            if fp != self.saved_fp {
                // egui stops repainting when idle; wake up to finish saving.
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        } else {
            ctx.request_repaint();
            let back = self.city_panel(ctx);
            if back && self.mode == Mode::City {
                self.start_leaving();
            }
        }

        // apply top-bar actions
        match tact {
            ToolbarAct::EnterCity => {
                if self.mode == Mode::Editor {
                    self.enter_city(ctx);
                }
            }
            ToolbarAct::BackToEditor => {
                if self.mode == Mode::Entering {
                    self.mode = Mode::Leaving;
                }
            }
            ToolbarAct::AddTextCenter => self.add_text_box(),
            ToolbarAct::AddImage(i) => self.add_image_asset(ctx, i),
            ToolbarAct::AddShape(i) => self.add_shape(ShapeKind::ALL[i]),
            ToolbarAct::Fit => {
                self.fit_page();
                self.user_zoomed = false;
            }
            ToolbarAct::ActualSize => {
                self.mcp_zoom_centered(1.0, egui::pos2(PAGE_W / 2.0, PAGE_H / 2.0));
            }
            ToolbarAct::Undo => self.do_undo(),
            ToolbarAct::Redo => self.do_redo(),
            ToolbarAct::Save => {
                if let Err(err) = self.save_current_document() {
                    self.set_status_notice(err);
                }
            }
            ToolbarAct::ResetSample => {
                self.flush_inspector_history_now();
                self.push_history_now();
                self.elements = sample::sample_document(
                    ctx,
                    &mut self.next_id,
                    &mut self.tex_counter,
                );
                self.z_generation = self.z_generation.wrapping_add(1);
                self.selected = None;
                self.multi_selection.clear();
                self.inspector_history_pending = None;
                self.drop_in = Some(0.0);
            }
            ToolbarAct::NewDocument => {
                self.flush_inspector_history_now();
                self.new_document(ctx);
            }
            ToolbarAct::OpenDialog => self.open_file_dialog(FileDialogMode::OpenDocument),
            ToolbarAct::SaveAsDialog => self.open_file_dialog(FileDialogMode::SaveDocumentAs),
            ToolbarAct::OpenRecent(path) => {
                self.flush_inspector_history_now();
                if let Err(err) = self.load_document_path(ctx, &path) {
                    self.set_status_notice(err);
                }
            }
            ToolbarAct::RecoverBackup => {
                self.flush_inspector_history_now();
                if let Err(err) = self.load_backup(ctx) {
                    self.set_status_notice(err);
                }
            }
            ToolbarAct::ImportMarkdown => self.open_file_dialog(FileDialogMode::ImportMarkdown),
            ToolbarAct::ExportMarkdown => self.open_file_dialog(FileDialogMode::ExportMarkdown),
            ToolbarAct::ExportPagePng => self.open_file_dialog(FileDialogMode::ExportPagePng),
            ToolbarAct::ExportPagePdf => self.open_file_dialog(FileDialogMode::ExportPagePdf),
            ToolbarAct::ExportCityPng => {
                let path = default_export_path(&self.save_path, "_city.png");
                if let Err(err) = self.start_city_export(ctx, path, None) {
                    self.set_status_notice(err);
                }
            }
            ToolbarAct::Template(index) => {
                self.flush_inspector_history_now();
                self.push_history_now();
                let elements = sample::template_document(
                    ctx,
                    index,
                    &mut self.next_id,
                    &mut self.tex_counter,
                );
                self.elements = elements;
                self.z_generation = self.z_generation.wrapping_add(1);
                self.selected = None;
                self.edit_mode = None;
                self.multi_selection.clear();
                self.drop_in = None;
                self.set_status_notice(format!(
                    "Template: {}",
                    sample::TEMPLATE_NAMES.get(index).copied().unwrap_or("—")
                ));
            }
            ToolbarAct::Theme(index) => {
                self.flush_inspector_history_now();
                self.push_history_now();
                sample::apply_theme(&mut self.elements, index);
                self.set_status_notice(format!(
                    "Theme: {}",
                    sample::THEME_NAMES.get(index).copied().unwrap_or("—")
                ));
            }
            ToolbarAct::Preset(index) => {
                self.flush_inspector_history_now();
                self.push_history_now();
                let els = sample::preset_elements(
                    index,
                    &mut self.next_id,
                    &mut self.tex_counter,
                );
                let last_id = els.last().map(|e| e.id);
                self.elements.extend(els);
                if let Some(id) = last_id {
                    self.selected = Some(id);
                    self.multi_selection = vec![id];
                }
                self.set_status_notice(format!(
                    "Inserted preset: {}",
                    sample::PRESET_NAMES.get(index).copied().unwrap_or("—")
                ));
            }
            ToolbarAct::None => {}
        }

        // Keep repainting while any micro-animation is in flight — egui goes
        // idle when nothing changes and would freeze them mid-frame.
        if self.mode == Mode::Editor {
            let animating = self.drop_in.is_some()
                || (self.hover_id.is_some() && self.hover_t < 1.0)
                || (self.hover_id.is_none() && self.hover_t > 0.0)
                || (self.selected.is_some() && self.sel_anim_t < 1.0)
                || ((self.snap_enabled && self.snap_fade < 0.99)
                    || (!self.snap_enabled && self.snap_fade > 0.01));
            if animating {
                ctx.request_repaint();
            }
        }

        // transition overlay: the chrome dims and gets scanlines as the
        // camera lifts off (and when it settles back). Paint directly on a
        // foreground layer so the overlay never blocks clicks on the chrome.
        if matches!(self.mode, Mode::Entering | Mode::Leaving) {
            let a = (std::f32::consts::PI * self.trans_p.clamp(0.0, 1.0))
                .sin()
                .clamp(0.0, 1.0);
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("wm_scanlines"),
            ));
            let rect = ctx.screen_rect();
            painter.rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(6, 8, 16, (115.0 * a) as u8),
            );
            let mut y = rect.top();
            while y < rect.bottom() {
                painter.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgba_unmultiplied(
                            L::TEAL.r(),
                            L::TEAL.g(),
                            L::TEAL.b(),
                            (26.0 * a) as u8,
                        ),
                    ),
                );
                y += 4.0;
            }
        }

        self.show_file_dialog(ctx);
        self.show_close_confirm(ctx);
        self.request_export_screenshot(ctx);
        self.tick_city_recording(ctx);
        if let Some(rec) = &self.city_recording {
            if !rec.waiting {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("wm_recording"),
                ));
                let r = ctx.screen_rect();
                let text = format!(
                    "REC CITY FLYTHROUGH  {:.1}s / {:.1}s  ·  {} frames",
                    rec.elapsed.min(rec.duration),
                    rec.duration,
                    rec.frames.len()
                );
                let galley = painter.layout_no_wrap(text, font_bold(11.0), L::PAPER);
                let pill = egui::Rect::from_min_size(
                    egui::pos2(r.right() - galley.size().x - 36.0, r.top() + 16.0),
                    galley.size() + egui::vec2(24.0, 12.0),
                );
                painter.rect_filled(
                    pill,
                    egui::Rounding::same(6.0),
                    egui::Color32::from_rgba_unmultiplied(10, 13, 22, 225),
                );
                painter.rect_stroke(
                    pill,
                    egui::Rounding::same(6.0),
                    egui::Stroke::new(1.2_f32, L::RED),
                );
                painter.galley(pill.min + egui::vec2(12.0, 6.0), galley, L::PAPER);
            }
        }

        if let Some((_, at)) = &self.status_notice {
            if at.elapsed().as_secs_f32() < 4.5 {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if let Some((_, at)) = &self.agent_activity {
            if at.elapsed().as_secs_f32() < 3.0 {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        if self.export_job.is_some() || self.city_recording.is_some() {
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([L::WIN_W, L::WIN_H])
            .with_min_inner_size([L::WIN_MIN_W, L::WIN_MIN_H])
            .with_title("WORDMAN — free-form word editor"),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "WORDMAN",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}