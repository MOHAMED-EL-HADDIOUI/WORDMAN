use egui::{Color32, FontFamily, FontId, TextureHandle};
use std::sync::Arc;

/// egui FontId for a text style at `size` px. The "bold", "serif-bold" and
/// "mono-bold" families are registered by `install_fonts()` with guaranteed
/// fallbacks, so an unbound family can never panic us.
pub fn text_font_id(kind: FontKind, bold: bool, size: f32) -> FontId {
    let family = match (kind, bold) {
        (FontKind::Sans, true) => FontFamily::Name(Arc::from("bold")),
        (FontKind::Serif, true) => FontFamily::Name(Arc::from("serif-bold")),
        (FontKind::Mono, true) => FontFamily::Name(Arc::from("mono-bold")),
        (k, false) => k.family(),
    };
    FontId::new(size.max(1.0), family)
}

/// Inline style overrides for a character range `[start, end)` inside a text
/// box. `None` fields inherit the text box's base style.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub start: usize,
    pub end: usize,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub fg: Option<Color32>,
    pub font_kind: Option<FontKind>,
    pub font_size: Option<f32>,
}

impl TextRun {
    pub fn is_empty_style(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.fg.is_none()
            && self.font_kind.is_none()
            && self.font_size.is_none()
    }

    pub fn same_style(&self, other: &TextRun) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.fg == other.fg
            && self.font_kind == other.font_kind
            && self.font_size == other.font_size
    }
}

/// Patch applied to inline runs. Only `Some` fields are changed.
#[derive(Debug, Clone, Default)]
pub struct TextRunPatch {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub fg: Option<Color32>,
    pub font_kind: Option<FontKind>,
    pub font_size: Option<f32>,
}

impl TextRunPatch {
    pub fn apply_to(&self, run: &mut TextRun) {
        if let Some(v) = self.bold {
            run.bold = Some(v);
        }
        if let Some(v) = self.italic {
            run.italic = Some(v);
        }
        if let Some(v) = self.underline {
            run.underline = Some(v);
        }
        if let Some(v) = self.fg {
            run.fg = Some(v);
        }
        if let Some(v) = self.font_kind {
            run.font_kind = Some(v);
        }
        if let Some(v) = self.font_size {
            run.font_size = Some(v);
        }
    }

    pub fn new_run(&self, start: usize, end: usize) -> TextRun {
        TextRun {
            start,
            end,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            fg: self.fg,
            font_kind: self.font_kind,
            font_size: self.font_size,
        }
    }
}

fn split_text_runs_at(runs: &mut Vec<TextRun>, pos: usize) {
    let mut out = Vec::with_capacity(runs.len() + 2);
    for run in runs.drain(..) {
        if run.start < pos && pos < run.end {
            let mut left = run.clone();
            left.end = pos;
            let mut right = run;
            right.start = pos;
            out.push(left);
            out.push(right);
        } else {
            out.push(run);
        }
    }
    *runs = out;
}

fn merge_text_runs(runs: &mut Vec<TextRun>, char_count: usize) {
    for run in runs.iter_mut() {
        run.start = run.start.min(char_count);
        run.end = run.end.min(char_count);
    }
    runs.retain(|r| r.start < r.end && !r.is_empty_style());
    runs.sort_by_key(|r| r.start);
    let mut merged: Vec<TextRun> = Vec::with_capacity(runs.len());
    for run in runs.drain(..) {
        if let Some(last) = merged.last_mut() {
            if last.end == run.start && last.same_style(&run) {
                last.end = run.end;
                continue;
            }
        }
        merged.push(run);
    }
    *runs = merged;
}

pub fn normalize_text_runs(runs: &mut Vec<TextRun>, char_count: usize) {
    for run in runs.iter_mut() {
        run.start = run.start.min(char_count);
        run.end = run.end.min(char_count);
    }
    runs.retain(|r| r.start < r.end);
    runs.sort_by_key(|r| r.start);
    let mut last_end = 0usize;
    runs.retain_mut(|r| {
        if r.start < last_end {
            r.start = last_end;
        }
        if r.start >= r.end {
            return false;
        }
        last_end = r.end;
        true
    });
    merge_text_runs(runs, char_count);
}

/// Apply a style patch to `[start, end)` while preserving existing overrides on
/// untouched fields.
pub fn apply_text_run_patch(
    runs: &mut Vec<TextRun>,
    start: usize,
    end: usize,
    patch: &TextRunPatch,
) {
    if start >= end {
        return;
    }
    let char_count = runs.iter().map(|r| r.end).max().unwrap_or(0).max(end);
    split_text_runs_at(runs, start);
    split_text_runs_at(runs, end);
    // Find uncovered gaps inside [start, end) and fill with new runs.
    let mut inside: Vec<TextRun> = runs
        .iter()
        .filter(|r| r.start >= start && r.end <= end)
        .cloned()
        .collect();
    inside.sort_by_key(|r| r.start);
    let mut covered = start;
    let mut new_runs = Vec::new();
    for r in &inside {
        if r.start > covered {
            let nr = patch.new_run(covered, r.start);
            if !nr.is_empty_style() {
                new_runs.push(nr);
            }
        }
        covered = covered.max(r.end);
    }
    if covered < end {
        let nr = patch.new_run(covered, end);
        if !nr.is_empty_style() {
            new_runs.push(nr);
        }
    }
    // Update existing runs inside the range.
    for r in runs.iter_mut() {
        if r.start >= start && r.end <= end {
            patch.apply_to(r);
        }
    }
    runs.extend(new_runs);
    merge_text_runs(runs, char_count);
}

/// Remove all inline overrides from `[start, end)`.
pub fn clear_text_run_range(runs: &mut Vec<TextRun>, start: usize, end: usize) {
    if start >= end {
        return;
    }
    let char_count = runs.iter().map(|r| r.end).max().unwrap_or(0).max(end);
    split_text_runs_at(runs, start);
    split_text_runs_at(runs, end);
    runs.retain(|r| !(r.start >= start && r.end <= end));
    merge_text_runs(runs, char_count);
}

/// Inline run affecting `char_index`, if any.
pub fn text_run_at(runs: &[TextRun], char_index: usize) -> Option<&TextRun> {
    runs.iter().rev().find(|r| r.start <= char_index && char_index < r.end)
}

/// The LayoutJob a Text element renders as. Shared by the canvas renderer,
/// the "Fit height to text" action and the overflow tests, so what you
/// measure is what you see. `scale` is the page→pixel zoom (1.0 = page px).
#[allow(clippy::too_many_arguments)]
pub fn text_job(
    text: &str,
    font_size: f32,
    font_kind: FontKind,
    bold: bool,
    italic: bool,
    underline: bool,
    fg: Color32,
    align: u8,
    drop_cap: bool,
    line_height: f32,
    letter_spacing: f32,
    wrap_width: f32,
    scale: f32,
) -> egui::text::LayoutJob {
    text_job_runs(
        text,
        &[],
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
        scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn text_job_runs(
    text: &str,
    runs: &[TextRun],
    font_size: f32,
    font_kind: FontKind,
    bold: bool,
    italic: bool,
    underline: bool,
    fg: Color32,
    align: u8,
    drop_cap: bool,
    line_height: f32,
    letter_spacing: f32,
    wrap_width: f32,
    scale: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width.max(1.0);
    job.halign = match align {
        1 => egui::Align::Center,
        2 => egui::Align::Max,
        _ => egui::Align::Min,
    };
    let append_styled = |job: &mut egui::text::LayoutJob,
                         slice: &str,
                         run: Option<&TextRun>,
                         cap_scale: f32| {
        let eff_bold = run.and_then(|r| r.bold).unwrap_or(bold);
        let eff_italic = run.and_then(|r| r.italic).unwrap_or(italic);
        let eff_underline = run.and_then(|r| r.underline).unwrap_or(underline);
        let eff_fg = run.and_then(|r| r.fg).unwrap_or(fg);
        let eff_kind = run.and_then(|r| r.font_kind).unwrap_or(font_kind);
        let eff_size = run.and_then(|r| r.font_size).unwrap_or(font_size) * cap_scale;
        job.append(
            slice,
            0.0,
            egui::TextFormat {
                font_id: text_font_id(eff_kind, eff_bold, eff_size * scale),
                color: eff_fg,
                italics: eff_italic,
                extra_letter_spacing: letter_spacing * scale,
                line_height: Some(if line_height > 0.0 {
                    eff_size * line_height * scale
                } else {
                    crate::layout::line_height_for(eff_size) * scale
                }),
                underline: if eff_underline {
                    egui::Stroke::new(1.2_f32, eff_fg)
                } else {
                    egui::Stroke::NONE
                },
                ..Default::default()
            },
        );
    };

    let append_range = |job: &mut egui::text::LayoutJob,
                        slice: &str,
                        range_runs: &[TextRun]| {
        if slice.is_empty() {
            return;
        }
        let chars: Vec<(usize, char)> = slice.char_indices().collect();
        let n = chars.len();
        let byte_at = |ci: usize| -> usize {
            if ci < n {
                chars[ci].0
            } else {
                slice.len()
            }
        };
        let mut cuts = vec![0usize, n];
        for r in range_runs {
            cuts.push(r.start.min(n));
            cuts.push(r.end.min(n));
        }
        cuts.sort_unstable();
        cuts.dedup();
        if cuts.len() <= 2 && range_runs.is_empty() {
            append_styled(job, slice, None, 1.0);
            return;
        }
        for pair in cuts.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if a >= b {
                continue;
            }
            let segment = &slice[byte_at(a)..byte_at(b)];
            let run = range_runs
                .iter()
                .rev()
                .find(|r| r.start <= a && r.end >= b);
            append_styled(job, segment, run, 1.0);
        }
    };

    if drop_cap {
        let mut chars = text.chars();
        if let Some(cap) = chars.next() {
            let cap_run = text_run_at(runs, 0).cloned();
            let cap_str = cap.to_string();
            append_styled(&mut job, &cap_str, cap_run.as_ref(), 3.1);
            let rest: String = chars.collect();
            let rest_n = rest.chars().count();
            let rest_runs: Vec<TextRun> = runs
                .iter()
                .filter_map(|r| {
                    if r.end <= 1 {
                        return None;
                    }
                    let start = r.start.saturating_sub(1);
                    let end = (r.end - 1).min(rest_n);
                    if start < end {
                        Some(TextRun {
                            start,
                            end,
                            ..r.clone()
                        })
                    } else {
                        None
                    }
                })
                .collect();
            append_range(&mut job, &rest, &rest_runs);
            return job;
        }
    }
    append_range(&mut job, text, runs);
    job
}

// Page metrics live in the design-token module; re-exported here so existing
// `model::PAGE_W` imports keep working.
pub use crate::layout::{PAGE_H, PAGE_W};

/// Frame style for image elements (drawn by the editor canvas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFrame {
    #[default]
    None,
    /// Thin ink border.
    Ink,
    /// White polaroid card with a deep bottom margin.
    Polaroid,
    /// White card with halftone-tape corners.
    Tape,
}

impl ImageFrame {
    pub const ALL: [ImageFrame; 4] = [
        ImageFrame::None,
        ImageFrame::Ink,
        ImageFrame::Polaroid,
        ImageFrame::Tape,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ImageFrame::None => "None",
            ImageFrame::Ink => "Ink border",
            ImageFrame::Polaroid => "Polaroid",
            ImageFrame::Tape => "Tape corners",
        }
    }
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => ImageFrame::Ink,
            2 => ImageFrame::Polaroid,
            3 => ImageFrame::Tape,
            _ => ImageFrame::None,
        }
    }
    pub fn as_u8(self) -> u8 {
        match self {
            ImageFrame::None => 0,
            ImageFrame::Ink => 1,
            ImageFrame::Polaroid => 2,
            ImageFrame::Tape => 3,
        }
    }
}

/// How an image fills its element box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFit {
    /// Preserve aspect ratio and fit inside the box (letterboxed).
    #[default]
    Contain,
    /// Preserve aspect ratio and fill the box, cropping any overflow.
    Cover,
    /// Stretch the image to the exact box dimensions.
    Stretch,
}

impl ImageFit {
    pub const ALL: [ImageFit; 3] = [ImageFit::Contain, ImageFit::Cover, ImageFit::Stretch];

    pub fn label(self) -> &'static str {
        match self {
            ImageFit::Contain => "Contain",
            ImageFit::Cover => "Cover",
            ImageFit::Stretch => "Stretch",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => ImageFit::Cover,
            2 => ImageFit::Stretch,
            _ => ImageFit::Contain,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            ImageFit::Contain => 0,
            ImageFit::Cover => 1,
            ImageFit::Stretch => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontKind {
    Sans,
    Serif,
    Mono,
}

impl FontKind {
    pub fn family(self) -> FontFamily {
        // "serif" is registered at startup (see main::install_fonts);
        // it falls back to the default proportional font if no serif
        // system font is present.
        match self {
            FontKind::Sans => FontFamily::Proportional,
            FontKind::Serif => FontFamily::Name(Arc::from("serif")),
            FontKind::Mono => FontFamily::Monospace,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FontKind::Sans => "Sans",
            FontKind::Serif => "Serif",
            FontKind::Mono => "Mono",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Star,
    Circle,
    Arrow,
    Rect,
}

impl ShapeKind {
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Star => "star",
            ShapeKind::Circle => "circle",
            ShapeKind::Arrow => "arrow",
            ShapeKind::Rect => "rect",
        }
    }
    pub fn from_label(s: &str) -> Self {
        match s {
            "star" => ShapeKind::Star,
            "circle" => ShapeKind::Circle,
            "arrow" => ShapeKind::Arrow,
            _ => ShapeKind::Rect,
        }
    }
    pub const ALL: [ShapeKind; 4] = [
        ShapeKind::Star,
        ShapeKind::Circle,
        ShapeKind::Arrow,
        ShapeKind::Rect,
    ];
}

#[derive(Clone)]
pub enum ElementKind {
    Text {
        text: String,
        font_size: f32,
        font_kind: FontKind,
        bold: bool,
        italic: bool,
        fg: Color32,
        align: u8, // 0 left, 1 center, 2 right
        underline: bool,
        /// Oversized first letter of the first paragraph (drop cap).
        drop_cap: bool,
        /// Multiplier for font size; 0.0 uses the default editorial leading.
        line_height: f32,
        /// Extra spacing between letters in page pixels.
        letter_spacing: f32,
        /// Inline per-character-range overrides, sorted and non-overlapping.
        runs: Vec<TextRun>,
    },
    Image {
        asset_name: String,
        /// Original encoded bytes for user-dropped images (so the document
        /// can be saved); None for built-in assets.
        bytes: Option<std::sync::Arc<[u8]>>,
        frame: ImageFrame,
        fit: ImageFit,
        /// Optional normalized crop rectangle `[u0, v0, u1, v1]` inside the image.
        crop: Option<[f32; 4]>,
    },
    Shape {
        shape: ShapeKind,
        label: String,
        fg: Color32,
    },
}

#[derive(Clone)]
pub struct Element {
    pub id: u64,
    pub kind: ElementKind,
    /// Page-pixel position of the top-left corner. Nothing ever reflows:
    /// these are the exact, final coordinates on the page.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub bg: Color32,
    pub texture: Option<TextureHandle>,
    /// Locked elements ignore move/resize/delete/nudge on the canvas.
    pub locked: bool,
}

impl Element {
    pub fn text_box(
        id: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bg: Color32,
        fg: Color32,
        text: impl Into<String>,
        font_size: f32,
        font_kind: FontKind,
        bold: bool,
        italic: bool,
    ) -> Self {
        Self {
            id,
            kind: ElementKind::Text {
                text: text.into(),
                font_size,
                font_kind,
                bold,
                italic,
                fg,
                align: 0,
                underline: false,
                drop_cap: false,
                line_height: 0.0,
                letter_spacing: 0.0,
                runs: Vec::new(),
            },
            x,
            y,
            w,
            h,
            bg,
            texture: None,
            locked: false,
        }
    }

    pub fn image_box(
        id: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        asset_name: impl Into<String>,
        texture: TextureHandle,
    ) -> Self {
        Self::image_box_with_bytes(id, x, y, w, h, asset_name, texture, None)
    }

    pub fn image_box_with_bytes(
        id: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        asset_name: impl Into<String>,
        texture: TextureHandle,
        bytes: Option<std::sync::Arc<[u8]>>,
    ) -> Self {
        Self {
            id,
            kind: ElementKind::Image {
                asset_name: asset_name.into(),
                bytes,
                frame: ImageFrame::None,
                fit: ImageFit::default(),
                crop: None,
            },
            x,
            y,
            w,
            h,
            bg: Color32::from_rgb(18, 20, 28),
            texture: Some(texture),
            locked: false,
        }
    }

    pub fn shape_box(
        id: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bg: Color32,
        fg: Color32,
        shape: ShapeKind,
        label: impl Into<String>,
    ) -> Self {
        Self {
            id,
            kind: ElementKind::Shape {
                shape,
                label: label.into(),
                fg,
            },
            x,
            y,
            w,
            h,
            bg,
            texture: None,
            locked: false,
        }
    }

    /// Chainable: oversized first letter for text boxes.
    pub fn with_drop_cap(mut self, v: bool) -> Self {
        if let ElementKind::Text { drop_cap, .. } = &mut self.kind {
            *drop_cap = v;
        }
        self
    }

    /// Chainable: frame style for image boxes.
    pub fn with_frame(mut self, f: ImageFrame) -> Self {
        if let ElementKind::Image { frame, .. } = &mut self.kind {
            *frame = f;
        }
        self
    }

    /// Chainable: fit style for image boxes.
    pub fn with_fit(mut self, value: ImageFit) -> Self {
        if let ElementKind::Image { fit, .. } = &mut self.kind {
            *fit = value;
        }
        self
    }

    /// Chainable: normalized crop rectangle `[u0, v0, u1, v1]` for images.
    pub fn with_crop(mut self, value: Option<[f32; 4]>) -> Self {
        if let ElementKind::Image { crop, .. } = &mut self.kind {
            *crop = value;
        }
        self
    }

    /// Chainable: lock against canvas edits.
    pub fn with_lock(mut self, v: bool) -> Self {
        self.locked = v;
        self
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, ElementKind::Text { .. })
    }

    pub fn is_shape(&self) -> bool {
        matches!(self.kind, ElementKind::Shape { .. })
    }

    /// Short label used in headers and as the city-building name.
    pub fn label(&self) -> String {
        match &self.kind {
            ElementKind::Image { asset_name, .. } => asset_name.clone(),
            ElementKind::Shape { shape, label, .. } => {
                if label.trim().is_empty() {
                    format!("{} shape", shape.label())
                } else {
                    label.trim().to_string()
                }
            }
            ElementKind::Text { text, .. } => {
                let line = text
                    .lines()
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty())
                    .unwrap_or("Text box");
                let mut s: String = line.chars().take(28).collect();
                if line.chars().count() > 28 {
                    s.push('…');
                }
                if s.is_empty() {
                    "Text box".to_string()
                } else {
                    s
                }
            }
        }
    }

    pub fn char_count(&self) -> usize {
        match &self.kind {
            ElementKind::Text { text, .. } => text.chars().count(),
            ElementKind::Image { .. } | ElementKind::Shape { .. } => 0,
        }
    }

    /// Wrapped preview lines, approximating the width of this box.
    /// Used for the text printed on the building in City View.
    pub fn preview_lines(&self) -> Vec<String> {
        match &self.kind {
            ElementKind::Image { .. } => Vec::new(),
            ElementKind::Shape { label, .. } => {
                if label.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![label.trim().to_string()]
                }
            }
            ElementKind::Text { text, font_size, .. } => {
                let chars_per_line =
                    ((self.w / (font_size * 0.56)).max(8.0).min(90.0)) as usize;
                let mut lines: Vec<String> = Vec::new();
                for para in text.split('\n') {
                    let mut cur = String::new();
                    for word in para.split_whitespace() {
                        if cur.is_empty() {
                            cur.push_str(word);
                        } else if cur.chars().count() + 1 + word.chars().count()
                            <= chars_per_line
                        {
                            cur.push(' ');
                            cur.push_str(word);
                        } else {
                            lines.push(cur);
                            cur = word.to_string();
                        }
                    }
                    lines.push(cur);
                }
                lines
            }
        }
    }

    /// City building height. Typography leads the skyline: long text boxes
    /// rise with their words, display sizes get a boost, and images stay as
    /// lower picture facades so headline/body towers dominate.
    pub fn city_height(&self) -> f32 {
        match &self.kind {
            ElementKind::Text { text, font_size, .. } => {
                let chars = text.chars().filter(|c| !c.is_whitespace()).count() as f32;
                let font_factor = (font_size / 20.0).clamp(0.6, 2.2);
                let body = chars * 0.036 * font_factor;
                let display_boost = ((font_size - 18.0).max(0.0) * 0.26).min(20.0);
                (2.4 + body + display_boost).clamp(2.4, 52.0)
            }
            ElementKind::Image { .. } => {
                let area_root = (self.w * self.h).sqrt();
                (4.0 + area_root * 0.022).clamp(4.0, 12.5)
            }
            ElementKind::Shape { .. } => {
                // Stickers become low, bright plinths in the city.
                let area_root = (self.w * self.h).sqrt();
                (2.2 + area_root * 0.010).clamp(2.2, 9.0)
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_runs_split_merge_and_clear() {
        let mut runs = Vec::new();
        apply_text_run_patch(
            &mut runs,
            2,
            8,
            &TextRunPatch {
                bold: Some(true),
                fg: Some(Color32::RED),
                ..Default::default()
            },
        );
        assert_eq!(runs.len(), 1);
        assert_eq!((runs[0].start, runs[0].end), (2, 8));
        apply_text_run_patch(
            &mut runs,
            5,
            11,
            &TextRunPatch {
                italic: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(runs.len(), 3);
        assert_eq!((runs[0].start, runs[0].end), (2, 5));
        assert_eq!((runs[1].start, runs[1].end), (5, 8));
        assert_eq!(runs[1].bold, Some(true));
        assert_eq!(runs[1].italic, Some(true));
        clear_text_run_range(&mut runs, 4, 9);
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].start, runs[0].end), (2, 4));
        assert_eq!(runs[0].bold, Some(true));
        assert_eq!((runs[1].start, runs[1].end), (9, 11));
        assert_eq!(runs[1].italic, Some(true));
        normalize_text_runs(&mut runs, 10);
        assert_eq!(runs.last().unwrap().end, 10);
    }

    #[test]
    fn inline_runs_build_multiple_layout_sections() {
        let runs = vec![
            TextRun {
                start: 0,
                end: 5,
                bold: Some(true),
                italic: None,
                underline: None,
                fg: Some(Color32::RED),
                font_kind: Some(FontKind::Mono),
                font_size: Some(24.0),
            },
            TextRun {
                start: 6,
                end: 11,
                bold: None,
                italic: Some(true),
                underline: Some(true),
                fg: None,
                font_kind: None,
                font_size: Some(12.0),
            },
        ];
        let job = text_job_runs(
            "Hello brave world",
            &runs,
            16.0,
            FontKind::Serif,
            false,
            false,
            false,
            Color32::BLACK,
            0,
            false,
            0.0,
            0.0,
            400.0,
            1.0,
        );
        assert!(job.sections.len() >= 4);
        assert!(job.sections.iter().any(|s| s.format.color == Color32::RED));
        assert!(job.sections.iter().any(|s| s.format.italics));
        assert!(job.sections.iter().any(|s| s.format.font_id.size == 24.0));
    }
}
