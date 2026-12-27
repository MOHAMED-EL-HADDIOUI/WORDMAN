//! Document persistence: JSON save/load plus a cheap fingerprint used for
//! autosave change-detection and undo/redo bookkeeping.

use crate::assets::{b64_decode, b64_encode, builtin_asset, decode_image, BUILTIN_NAMES};
use crate::model::{Element, ElementKind, FontKind, ImageFit, ShapeKind, TextRun};
use egui::{Color32, Context};
use serde::{Deserialize, Serialize};

pub const SAVE_PATH: &str = "wordman_document.json";

#[derive(Serialize, Deserialize)]
struct SavedDoc {
    elements: Vec<SavedElement>,
}

#[derive(Serialize, Deserialize)]
struct SavedElement {
    id: u64,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bg: [u8; 4],
    /// `#[serde(default)]` keeps documents saved before this field existed loadable.
    #[serde(default)]
    locked: bool,
    kind: SavedKind,
}

#[derive(Serialize, Deserialize)]
enum SavedKind {
    Text {
        text: String,
        font_size: f32,
        font_kind: String,
        bold: bool,
        italic: bool,
        fg: [u8; 4],
        align: u8,
        underline: bool,
        #[serde(default)]
        drop_cap: bool,
        #[serde(default)]
        line_height: f32,
        #[serde(default)]
        letter_spacing: f32,
        #[serde(default)]
        runs: Vec<SavedTextRun>,
    },
    Image {
        asset_name: String,
        png_b64: Option<String>,
        #[serde(default)]
        frame: u8,
        #[serde(default)]
        fit: u8,
        #[serde(default)]
        crop: Option<[f32; 4]>,
    },
    Shape {
        shape: String,
        label: String,
        fg: [u8; 4],
    },
}

#[derive(Serialize, Deserialize, Default)]
struct SavedTextRun {
    start: usize,
    end: usize,
    #[serde(default)]
    bold: Option<bool>,
    #[serde(default)]
    italic: Option<bool>,
    #[serde(default)]
    underline: Option<bool>,
    #[serde(default)]
    fg: Option<[u8; 4]>,
    #[serde(default)]
    font_kind: Option<String>,
    #[serde(default)]
    font_size: Option<f32>,
}

fn saved_run(run: &TextRun) -> SavedTextRun {
    SavedTextRun {
        start: run.start,
        end: run.end,
        bold: run.bold,
        italic: run.italic,
        underline: run.underline,
        fg: run.fg.map(col),
        font_kind: run.font_kind.map(|k| font_kind_label(k).to_string()),
        font_size: run.font_size,
    }
}

fn run_from_saved(run: SavedTextRun) -> TextRun {
    TextRun {
        start: run.start,
        end: run.end,
        bold: run.bold,
        italic: run.italic,
        underline: run.underline,
        fg: run.fg.map(uncol),
        font_kind: run.font_kind.as_deref().map(font_kind_from),
        font_size: run.font_size,
    }
}

fn col(c: Color32) -> [u8; 4] {
    [c.r(), c.g(), c.b(), c.a()]
}

fn uncol(a: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(a[0], a[1], a[2], a[3])
}

fn font_kind_label(k: FontKind) -> &'static str {
    match k {
        FontKind::Sans => "Sans",
        FontKind::Serif => "Serif",
        FontKind::Mono => "Mono",
    }
}

fn font_kind_from(s: &str) -> FontKind {
    match s {
        "Serif" => FontKind::Serif,
        "Mono" => FontKind::Mono,
        _ => FontKind::Sans,
    }
}

fn saved_doc(elements: &[Element]) -> SavedDoc {
    let saved: Vec<SavedElement> = elements
        .iter()
        .map(|el| {
            let kind = match &el.kind {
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
                } => SavedKind::Text {
                    text: text.clone(),
                    font_size: *font_size,
                    font_kind: font_kind_label(*font_kind).to_string(),
                    bold: *bold,
                    italic: *italic,
                    fg: col(*fg),
                    align: *align,
                    underline: *underline,
                    drop_cap: *drop_cap,
                    line_height: *line_height,
                    letter_spacing: *letter_spacing,
                    runs: runs.iter().map(saved_run).collect(),
                },
                ElementKind::Image {
                    asset_name,
                    bytes,
                    frame,
                    fit,
                    crop,
                } => SavedKind::Image {
                    asset_name: asset_name.clone(),
                    png_b64: bytes.as_ref().map(|b| b64_encode(b)),
                    frame: frame.as_u8(),
                    fit: fit.as_u8(),
                    crop: *crop,
                },
                ElementKind::Shape { shape, label, fg } => SavedKind::Shape {
                    shape: shape.label().to_string(),
                    label: label.clone(),
                    fg: col(*fg),
                },
            };
            SavedElement {
                id: el.id,
                x: el.x,
                y: el.y,
                w: el.w,
                h: el.h,
                bg: col(el.bg),
                locked: el.locked,
                kind,
            }
        })
        .collect();
    SavedDoc { elements: saved }
}

/// Serialize the document to its persisted JSON shape (`{"elements": [...]}`)
/// for the MCP control server.
pub fn document_to_value(elements: &[Element]) -> serde_json::Value {
    serde_json::to_value(saved_doc(elements)).unwrap_or(serde_json::Value::Null)
}

/// Serialize one element in the same shape used inside saved documents.
pub fn element_to_value(el: &Element) -> serde_json::Value {
    serde_json::to_value(saved_doc(std::slice::from_ref(el)))
        .ok()
        .and_then(|doc| doc.get("elements")?.get(0).cloned())
        .unwrap_or(serde_json::Value::Null)
}

/// Save to an explicit path (tests use this instead of the CWD-relative
/// default so they never touch the real document).
pub fn save_document_to(
    path: &std::path::Path,
    elements: &[Element],
) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(&saved_doc(elements))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(path, json)
}

pub fn load_document(ctx: &Context) -> Option<Vec<Element>> {
    load_document_from(std::path::Path::new(SAVE_PATH), ctx)
}

/// Load from an explicit path.
pub fn load_document_from(path: &std::path::Path, ctx: &Context) -> Option<Vec<Element>> {
    let raw = std::fs::read_to_string(path).ok()?;
    let doc: SavedDoc = serde_json::from_str(&raw).ok()?;
    let out = elements_from_saved(ctx, doc)?;
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Parse and instantiate elements from a persisted-shape JSON value. Unlike
/// `load_document_from`, an empty element list is valid here.
pub fn elements_from_value(ctx: &Context, value: serde_json::Value) -> Option<Vec<Element>> {
    let doc: SavedDoc = serde_json::from_value(value).ok()?;
    elements_from_saved(ctx, doc)
}

fn elements_from_saved(ctx: &Context, doc: SavedDoc) -> Option<Vec<Element>> {
    let mut tex_counter: u64 = 9000;
    let mut out: Vec<Element> = Vec::new();
    for s in doc.elements {
        let el = match s.kind {
            SavedKind::Text {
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
                let mut e = Element::text_box(
                    s.id,
                    s.x,
                    s.y,
                    s.w,
                    s.h,
                    uncol(s.bg),
                    uncol(fg),
                    text,
                    font_size,
                    font_kind_from(&font_kind),
                    bold,
                    italic,
                );
                if let ElementKind::Text {
                    align: a,
                    underline: u,
                    drop_cap: dc,
                    line_height: lh,
                    letter_spacing: ls,
                    runs: rs,
                    ..
                } = &mut e.kind
                {
                    *a = align.min(2);
                    *u = underline;
                    *dc = drop_cap;
                    *lh = line_height;
                    *ls = letter_spacing;
                    *rs = runs.into_iter().map(run_from_saved).collect();
                }
                e
            }
            SavedKind::Image {
                asset_name,
                png_b64,
                frame,
                fit,
                crop,
            } => {
                let frame = crate::model::ImageFrame::from_u8(frame);
                let fit = ImageFit::from_u8(fit);
                let el = if let Some(b64) = png_b64 {
                    let bytes = b64_decode(&b64)?;
                    let img = decode_image(&bytes)?;
                    tex_counter += 1;
                    let tex = ctx.load_texture(
                        format!("restored-{}-{}", asset_name, tex_counter),
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    Element::image_box_with_bytes(
                        s.id,
                        s.x,
                        s.y,
                        s.w,
                        s.h,
                        asset_name,
                        tex,
                        Some(std::sync::Arc::from(bytes.into_boxed_slice())),
                    )
                } else {
                    let idx = BUILTIN_NAMES
                        .iter()
                        .position(|n| *n == asset_name.as_str())
                        .unwrap_or(0);
                    let asset = builtin_asset(idx);
                    tex_counter += 1;
                    let tex = ctx.load_texture(
                        format!("restored-{}-{}", asset_name, tex_counter),
                        asset.image,
                        egui::TextureOptions::LINEAR,
                    );
                    Element::image_box(s.id, s.x, s.y, s.w, s.h, asset.name, tex)
                };
                el.with_frame(frame).with_fit(fit).with_crop(crop)
            }
            SavedKind::Shape { shape, label, fg } => Element::shape_box(
                s.id,
                s.x,
                s.y,
                s.w,
                s.h,
                uncol(s.bg),
                uncol(fg),
                ShapeKind::from_label(&shape),
                label,
            ),
        }
        .with_lock(s.locked);
        out.push(el);
    }
    Some(out)
}

/// FNV-1a fingerprint over everything that affects the saved document.
pub fn fingerprint(elements: &[Element]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x100000001b3);
    };
    let mixf = |mix: &mut dyn FnMut(u64), v: f32| mix(v.to_bits() as u64);
    for el in elements {
        mix(el.id);
        mixf(&mut mix, el.x);
        mixf(&mut mix, el.y);
        mixf(&mut mix, el.w);
        mixf(&mut mix, el.h);
        mix(el.locked as u64);
        for b in col(el.bg) {
            mix(b as u64);
        }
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
                mix(1);
                for b in text.as_bytes() {
                    mix(*b as u64);
                }
                mixf(&mut mix, *font_size);
                mix(*font_kind as u64);
                mix(*bold as u64);
                mix(*italic as u64);
                mix(*align as u64);
                mix(*underline as u64);
                mix(*drop_cap as u64);
                mixf(&mut mix, *line_height);
                mixf(&mut mix, *letter_spacing);
                for b in col(*fg) {
                    mix(b as u64);
                }
                for run in runs {
                    mix(run.start as u64);
                    mix(run.end as u64);
                    mix(run.bold.unwrap_or(false) as u64 | ((run.bold.is_some() as u64) << 1));
                    mix(run.italic.unwrap_or(false) as u64 | ((run.italic.is_some() as u64) << 1));
                    mix(run.underline.unwrap_or(false) as u64 | ((run.underline.is_some() as u64) << 1));
                    match run.fg {
                        Some(c) => {
                            mix(1);
                            for b in col(c) {
                                mix(b as u64);
                            }
                        }
                        None => mix(0),
                    }
                    match run.font_kind {
                        Some(k) => {
                            mix(1 + k as u64);
                        }
                        None => mix(0),
                    }
                    match run.font_size {
                        Some(sz) => {
                            mix(1);
                            mixf(&mut mix, sz);
                        }
                        None => mix(0),
                    }
                }
            }
            ElementKind::Image {
                asset_name,
                bytes,
                frame,
                fit,
                crop,
            } => {
                mix(2);
                for b in asset_name.as_bytes() {
                    mix(*b as u64);
                }
                mix(frame.as_u8() as u64);
                mix(fit.as_u8() as u64);
                match crop {
                    Some([u0, v0, u1, v1]) => {
                        mix(1);
                        mixf(&mut mix, *u0);
                        mixf(&mut mix, *v0);
                        mixf(&mut mix, *u1);
                        mixf(&mut mix, *v1);
                    }
                    None => mix(0),
                }
                match bytes {
                    Some(b) => {
                        mix(b.len() as u64);
                        for byte in b.iter() {
                            mix(*byte as u64);
                        }
                    }
                    None => mix(0),
                }
            }
            ElementKind::Shape { shape, label, fg } => {
                mix(3);
                mix(*shape as u64);
                for b in label.as_bytes() {
                    mix(*b as u64);
                }
                for b in col(*fg) {
                    mix(b as u64);
                }
            }
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FontKind, ImageFrame, ImageFit, ShapeKind};

    /// A document exercising every persisted field, including the ones added
    /// after the first release (serde defaults must not change them).
    fn rich_document() -> Vec<Element> {
        let mut text = Element::text_box(
            1, 64.0, 64.0, 340.0, 160.0, PAPER_C, INK_C, "Hello op-ed.", 18.0,
            FontKind::Serif, true, false,
        )
        .with_drop_cap(true);
        if let ElementKind::Text {
            line_height,
            letter_spacing,
            runs,
            ..
        } = &mut text.kind
        {
            *line_height = 1.25;
            *letter_spacing = 0.4;
            runs.push(TextRun {
                start: 0,
                end: 5,
                bold: Some(true),
                italic: Some(false),
                underline: None,
                fg: Some(Color32::from_rgb(229, 50, 59)),
                font_kind: Some(FontKind::Mono),
                font_size: Some(20.0),
            });
        }
        vec![
            text,
            Element::image_box(2, 420.0, 64.0, 200.0, 133.0, "tv_static_eye.png", fake_tex())
                .with_frame(ImageFrame::Polaroid)
                .with_fit(ImageFit::Cover)
                .with_crop(Some([0.05, 0.1, 0.95, 0.9])),
            Element::shape_box(3, 64.0, 240.0, 120.0, 80.0, PAPER_C, INK_C, ShapeKind::Star, "WOW!")
                .with_lock(true),
        ]
    }

    const PAPER_C: Color32 = Color32::from_rgb(246, 241, 228);
    const INK_C: Color32 = Color32::from_rgb(24, 22, 30);

    fn fake_tex() -> egui::TextureHandle {
        let ctx = egui::Context::default();
        let img = egui::ColorImage::example();
        ctx.load_texture("test-tex", img, egui::TextureOptions::LINEAR)
    }

    #[test]
    fn document_round_trip_is_identical() {
        // Serialising before a City View round trip and after returning must
        // give the identical result: save → load → save must be byte-identical.
        let dir = std::env::temp_dir().join(format!("wordman_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = dir.join("before.json");
        let p2 = dir.join("after.json");

        let els = rich_document();
        save_document_to(&p1, &els).unwrap();
        let ctx = egui::Context::default();
        let loaded = load_document_from(&p1, &ctx).expect("document loads");
        assert_eq!(loaded.len(), els.len());
        save_document_to(&p2, &loaded).unwrap();

        let a = std::fs::read_to_string(&p1).unwrap();
        let b = std::fs::read_to_string(&p2).unwrap();
        assert_eq!(a, b, "re-serialising a loaded document must be byte-identical");

        // The new fields survive the trip.
        assert!(matches!(
            &loaded[0].kind,
            ElementKind::Text { drop_cap: true, line_height, letter_spacing, runs, .. }
                if (*line_height - 1.25).abs() < 1e-6
                    && (*letter_spacing - 0.4).abs() < 1e-6
                    && runs.len() == 1
                    && runs[0].start == 0
                    && runs[0].end == 5
                    && runs[0].bold == Some(true)
                    && runs[0].fg == Some(Color32::from_rgb(229, 50, 59))
                    && runs[0].font_kind == Some(FontKind::Mono)
        ));
        assert!(matches!(
            &loaded[1].kind,
            ElementKind::Image {
                frame: ImageFrame::Polaroid,
                fit: ImageFit::Cover,
                crop: Some([u0, v0, u1, v1]),
                ..
            } if (*u0 - 0.05).abs() < 1e-6 && (*v0 - 0.1).abs() < 1e-6
                && (*u1 - 0.95).abs() < 1e-6 && (*v1 - 0.9).abs() < 1e-6
        ));
        assert!(loaded[2].locked);
        // And the fingerprint sees them.
        let mut tampered = loaded.clone();
        if let ElementKind::Text { drop_cap, .. } = &mut tampered[0].kind {
            *drop_cap = false;
        }
        assert_ne!(fingerprint(&els), fingerprint(&tampered));
        if let ElementKind::Image { fit, .. } = &mut tampered[1].kind {
            *fit = ImageFit::Stretch;
        }
        assert_ne!(fingerprint(&loaded), fingerprint(&tampered));
        let mut tampered_run = loaded.clone();
        if let ElementKind::Text { runs, .. } = &mut tampered_run[0].kind {
            runs[0].bold = Some(false);
        }
        assert_ne!(fingerprint(&loaded), fingerprint(&tampered_run));
        let mut tampered_crop = loaded.clone();
        if let ElementKind::Image { crop, .. } = &mut tampered_crop[1].kind {
            *crop = None;
        }
        assert_ne!(fingerprint(&loaded), fingerprint(&tampered_crop));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_documents_without_new_fields_still_load() {
        // A document serialised before locked/drop_cap/frame existed must
        // load with defaults instead of failing.
        let legacy = r#"{
  "elements": [
    {
      "id": 7, "x": 10.0, "y": 20.0, "w": 100.0, "h": 50.0,
      "bg": [255, 255, 255, 255],
      "kind": { "Text": { "text": "old", "font_size": 12.0, "font_kind": "Sans",
        "bold": false, "italic": false, "fg": [0, 0, 0, 255], "align": 0, "underline": false } }
    },
    {
      "id": 8, "x": 120.0, "y": 20.0, "w": 100.0, "h": 50.0,
      "bg": [255, 255, 255, 255],
      "kind": { "Image": { "asset_name": "tv_static_eye.png", "png_b64": null } }
    }
  ]
}"#;
        let dir = std::env::temp_dir().join(format!("wordman_legacy_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("legacy.json");
        std::fs::write(&p, legacy).unwrap();
        let ctx = egui::Context::default();
        let els = load_document_from(&p, &ctx).expect("legacy document loads");
        assert_eq!(els.len(), 2);
        assert!(!els[0].locked);
        assert!(matches!(
            &els[0].kind,
            ElementKind::Text {
                drop_cap: false,
                line_height,
                letter_spacing,
                runs,
                ..
            } if *line_height == 0.0 && *letter_spacing == 0.0 && runs.is_empty()
        ));
        assert!(matches!(
            &els[1].kind,
            ElementKind::Image {
                frame: ImageFrame::None,
                fit: ImageFit::Contain,
                crop: None,
                ..
            }
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprint_detects_dropped_image_bytes_changes() {
        let mut a = vec![7u8; 4096];
        let mut b = a.clone();
        b[2048] = 9;
        let mk = |bytes: &[u8]| {
            let bytes: std::sync::Arc<[u8]> = std::sync::Arc::from(bytes.to_vec().into_boxed_slice());
            Element::image_box_with_bytes(
                1,
                0.0,
                0.0,
                100.0,
                100.0,
                "drop.png",
                fake_tex(),
                Some(bytes),
            )
        };
        assert_ne!(fingerprint(&[mk(&a)]), fingerprint(&[mk(&b)]));
        a[2048] = 9;
        assert_eq!(fingerprint(&[mk(&a)]), fingerprint(&[mk(&b)]));
    }

    #[test]
    fn city_view_round_trip_preserves_serialization() {
        let dir = std::env::temp_dir().join(format!("wordman_city_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let before_path = dir.join("before_city.json");
        let after_path = dir.join("after_city.json");
        let els = rich_document();
        save_document_to(&before_path, &els).unwrap();

        let ctx = egui::Context::default();
        let loaded = load_document_from(&before_path, &ctx).expect("document loads");
        let before_fp = fingerprint(&loaded);
        // Entering City View snapshots the elements into buildings; returning
        // to the editor must leave the persisted document untouched.
        let snapshot = crate::city::CitySnapshot::build(&ctx, &loaded);
        assert_eq!(snapshot.buildings.len(), loaded.len());
        save_document_to(&after_path, &loaded).unwrap();

        assert_eq!(fingerprint(&els), before_fp);
        assert_eq!(
            std::fs::read_to_string(&before_path).unwrap(),
            std::fs::read_to_string(&after_path).unwrap(),
            "serialization before and after the City View round trip must match"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
