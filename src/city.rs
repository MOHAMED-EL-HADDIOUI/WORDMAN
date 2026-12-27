//! City View: a small software 3D renderer drawn into egui's painter.
//! Every page element becomes a building at its exact page position.
//! Text buildings grow with their text; image buildings carry their
//! picture on their front (+Z) and east (+X) faces.

use crate::model::{Element, PAGE_H, PAGE_W};
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureId, Vec2,
};

pub const WORLD_SCALE: f32 = 0.075;
pub const CITY_POS: V3 = V3 {
    x: 62.0,
    y: 48.0,
    z: 104.0,
};
pub const CITY_TARGET: V3 = V3 {
    x: 0.0,
    y: 5.0,
    z: 0.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl V3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn scale(self, s: f32) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
    fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: V3) -> V3 {
        V3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn norm(self) -> V3 {
        let l = self.len();
        if l < 1e-6 {
            V3::new(0.0, 0.0, 1.0)
        } else {
            self.scale(1.0 / l)
        }
    }
    fn lerp(self, o: V3, t: f32) -> V3 {
        self.add(o.sub(self).scale(t))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub pos: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
}

impl Camera {
    pub fn from_look(pos: V3, target: V3, speed: f32) -> Self {
        let d = target.sub(pos).norm();
        Self {
            pos,
            yaw: d.x.atan2(d.z),
            pitch: d.y.clamp(-1.0, 1.0).asin(),
            speed,
        }
    }
    pub fn city_start() -> Self {
        Self::from_look(CITY_POS, CITY_TARGET, 22.0)
    }
    pub fn dir(&self) -> V3 {
        let cp = self.pitch.cos();
        V3::new(self.yaw.sin() * cp, self.pitch.sin(), self.yaw.cos() * cp)
    }
    pub fn target_at(&self, dist: f32) -> V3 {
        self.pos.add(self.dir().scale(dist))
    }
    pub fn right(&self) -> V3 {
        self.dir().cross(V3::new(0.0, 1.0, 0.0)).norm()
    }
    pub fn move_by(&mut self, dt: f32, fwd: bool, back: bool, left: bool, right: bool, up: bool, down: bool) {
        let sp = self.speed * dt;
        let d = self.dir();
        let r = self.right();
        let mut delta = V3::new(0.0, 0.0, 0.0);
        if fwd {
            delta = delta.add(d.scale(sp));
        }
        if back {
            delta = delta.sub(d.scale(sp));
        }
        if right {
            delta = delta.add(r.scale(sp));
        }
        if left {
            delta = delta.sub(r.scale(sp));
        }
        if up {
            delta = delta.add(V3::new(0.0, sp, 0.0));
        }
        if down {
            delta = delta.sub(V3::new(0.0, sp, 0.0));
        }
        self.pos = self.pos.add(delta);
        if self.pos.y < 1.2 {
            self.pos.y = 1.2;
        }
    }
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Building heights grow from flat page tiles to full towers during the
/// first part of the transition.
pub fn height_scale_for_p(p: f32) -> f32 {
    smoothstep(0.06, 0.62, p)
}

/// Time-of-day + animation clock shared by every atmospheric effect.
/// `day_t` runs 0..1 (0 = midnight, 0.5 = noon); `time` is seconds and
/// drives clouds, flicker, beacons and shooting stars.
#[derive(Debug, Clone, Copy)]
pub struct Atmosphere {
    pub day_t: f32,
    pub time: f32,
}

impl Atmosphere {
    /// Sun elevation sine: +1 at noon, -1 at midnight.
    pub fn sun_sin(&self) -> f32 {
        ((self.day_t - 0.25) * std::f32::consts::TAU).sin()
    }
    /// 0 = full night, 1 = full day, with smooth dawn/dusk ramps.
    pub fn daylight(&self) -> f32 {
        smoothstep(-0.24, 0.30, self.sun_sin())
    }
    pub fn night(&self) -> f32 {
        1.0 - self.daylight()
    }
    /// Dusk/dawn intensity: peaks when the sun crosses the horizon.
    pub fn dusk(&self) -> f32 {
        1.0 - (self.sun_sin().abs() / 0.38).clamp(0.0, 1.0)
    }
    pub fn clock_label(&self) -> String {
        let mins = ((self.day_t % 1.0) * 1440.0) as i32;
        format!("{:02}:{:02}", (mins / 60) % 24, mins % 60)
    }
}

pub fn transition_camera(p: f32, city_pos: V3, city_target: V3) -> Camera {
    let pe = ease_in_out(p);
    let top_pos = V3::new(0.0, 92.0, 58.0);
    let top_target = V3::new(0.0, 0.0, 0.0);
    let ctrl_pos = top_pos.lerp(city_pos, 0.42).add(V3::new(0.0, 14.0, 0.0));
    let ctrl_tgt = top_target.lerp(city_target, 0.35).add(V3::new(0.0, 9.0, 0.0));
    let bez = |a: V3, c: V3, b: V3, t: f32| {
        let u = 1.0 - t;
        a.scale(u * u)
            .add(c.scale(2.0 * u * t))
            .add(b.scale(t * t))
    };
    let pos = bez(top_pos, ctrl_pos, city_pos, pe);
    let tgt = bez(top_target, ctrl_tgt, city_target, pe);
    Camera::from_look(pos, tgt, 22.0)
}

// ---------------------------------------------------------------- snapshot

const FRONT_COLORS: [Color32; 6] = [
    Color32::from_rgb(38, 64, 96),
    Color32::from_rgb(22, 84, 96),
    Color32::from_rgb(62, 48, 104),
    Color32::from_rgb(24, 84, 74),
    Color32::from_rgb(96, 44, 78),
    Color32::from_rgb(46, 58, 86),
];
const SIDE_COLORS: [Color32; 6] = [
    Color32::from_rgb(24, 42, 68),
    Color32::from_rgb(14, 54, 66),
    Color32::from_rgb(40, 32, 74),
    Color32::from_rgb(15, 56, 50),
    Color32::from_rgb(66, 30, 56),
    Color32::from_rgb(30, 38, 60),
];
const ROOF_COLORS: [Color32; 6] = [
    Color32::from_rgb(16, 28, 44),
    Color32::from_rgb(10, 36, 44),
    Color32::from_rgb(26, 20, 48),
    Color32::from_rgb(10, 38, 34),
    Color32::from_rgb(42, 20, 38),
    Color32::from_rgb(20, 26, 42),
];

pub struct Building {
    pub id: u64,
    pub label: String,
    pub is_text: bool,
    pub minx: f32,
    pub maxx: f32,
    pub minz: f32,
    pub maxz: f32,
    pub height: f32,
    pub bg: Color32,
    /// Shape elements: their own colour overrides the palette front.
    pub accent: Option<Color32>,
    /// Image elements: their picture, printed on front + east faces.
    pub texture: Option<TextureHandle>,
    /// Normalized crop rectangle [u0,v0,u1,v1] for image facades.
    pub crop: Option<[f32; 4]>,
    /// Text elements: a generated facade texture carrying their words.
    pub facade: Option<TextureHandle>,
    pub seed: u64,
}

struct DecoTower {
    minx: f32,
    maxx: f32,
    minz: f32,
    maxz: f32,
    height: f32,
    seed: u64,
}

pub struct CitySnapshot {
    pub buildings: Vec<Building>,
    deco: Vec<DecoTower>,
}

/// Render a text building's words onto a facade texture (perspective
/// correct in 3D, unlike screen-space glyphs).
fn facade_texture(
    ctx: &egui::Context,
    id: u64,
    idx: usize,
    label: &str,
    preview: &[String],
) -> TextureHandle {
    use crate::assets::Canvas;
    let front = FRONT_COLORS[idx % FRONT_COLORS.len()];
    let mut c = Canvas::new(512, 512, front);
    // panel borders
    c.rect_outline(6, 6, 500, 500, 3, darken(front, 0.5));
    c.rect_outline(14, 14, 484, 484, 1, darken(front, 0.65));
    // heading
    let head: String = label.chars().take(38).collect();
    c.text(22, 24, 3, Color32::from_rgb(255, 220, 130), &head);
    c.rect(22, 50, 468, 3, darken(front, 0.55));
    // body: rewrap preview text to 40 chars/line in chunky pixel type
    let full = preview.join(" ");
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in full.split_whitespace() {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.chars().count() + 1 + word.chars().count() <= 40 {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur);
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    let cream = Color32::from_rgb(238, 240, 235);
    for (i, line) in lines.iter().take(19).enumerate() {
        c.text(22, 66 + i as i32 * 23, 2, cream, line);
    }
    if lines.len() > 19 {
        c.text(22, 66 + 19 * 23, 2, Color32::from_rgb(255, 200, 90), "...");
    }
    ctx.load_texture(
        format!("wordman_facade_{}", id),
        c.into_image(),
        egui::TextureOptions::LINEAR,
    )
}

fn hash64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^= x >> 33;
    x
}

impl CitySnapshot {
    pub fn build(ctx: &egui::Context, elements: &[Element]) -> Self {
        let mut buildings: Vec<Building> = Vec::new();
        for (i, el) in elements.iter().enumerate() {
            let minx = (el.x - PAGE_W / 2.0) * WORLD_SCALE;
            let maxx = (el.x + el.w - PAGE_W / 2.0) * WORLD_SCALE;
            let minz = (el.y - PAGE_H / 2.0) * WORLD_SCALE;
            let maxz = (el.y + el.h - PAGE_H / 2.0) * WORLD_SCALE;
            let preview = el.preview_lines();
            let label = el.label();
            let facade = if el.is_text() {
                Some(facade_texture(ctx, el.id, i, &label, &preview))
            } else {
                None
            };
            let accent = if el.is_shape() { Some(el.bg) } else { None };
            let crop = match &el.kind {
                crate::model::ElementKind::Image { crop, .. } => *crop,
                _ => None,
            };
            buildings.push(Building {
                id: el.id,
                label,
                is_text: el.is_text(),
                minx,
                maxx,
                minz,
                maxz,
                height: el.city_height(),
                bg: el.bg,
                accent,
                texture: el.texture.clone(),
                crop,
                facade,
                seed: hash64(el.id.wrapping_mul(0x9e3779b97f4a7c15) ^ 0x51ab),
            });
        }
        // Distant decorative skyline ring (SGI-style endless city).
        let mut deco = Vec::new();
        for i in 0..46u64 {
            let a = i as f32 * 2.39996;
            let r = 120.0 + (hash64(i * 7919 + 13) % 60) as f32;
            let cx = a.cos() * r;
            let cz = a.sin() * r * 0.82;
            let w = 4.0 + (hash64(i * 31 + 7) % 6) as f32;
            let d = 4.0 + (hash64(i * 17 + 3) % 6) as f32;
            deco.push(DecoTower {
                minx: cx - w / 2.0,
                maxx: cx + w / 2.0,
                minz: cz - d / 2.0,
                maxz: cz + d / 2.0,
                height: 5.0 + (hash64(i * 57 + 29) % 26) as f32,
                seed: hash64(i * 104729 + 5),
            });
        }
        Self { buildings, deco }
    }

    pub fn building_center(&self, i: usize) -> Option<V3> {
        self.buildings.get(i).map(|b| {
            V3::new(
                (b.minx + b.maxx) / 2.0,
                b.height * 0.45,
                (b.minz + b.maxz) / 2.0,
            )
        })
    }
}

/// Ray-cast from the camera through a screen point; returns the nearest
/// building hit (for click-to-fly-to).
pub fn pick_building(
    cam: &Camera,
    snap: &CitySnapshot,
    screen_pos: Pos2,
    rect: Rect,
    height_scale: f32,
) -> Option<usize> {
    let fwd = cam.dir();
    let right = cam.right();
    let up = right.cross(fwd).norm();
    let focal = (rect.height() * 0.5) / (32.5f32.to_radians().tan());
    let c = rect.center();
    let dir = fwd
        .add(right.scale((screen_pos.x - c.x) / focal))
        .add(up.scale(-(screen_pos.y - c.y) / focal))
        .norm();
    let mut best: Option<(f32, usize)> = None;
    for (i, b) in snap.buildings.iter().enumerate() {
        let top = b.height * height_scale;
        let (mut tmin, mut tmax) = (0.0f32, f32::INFINITY);
        let mut ok = true;
        for (origin, d, mn, mx) in [
            (cam.pos.x, dir.x, b.minx, b.maxx),
            (cam.pos.y, dir.y, 0.0, top),
            (cam.pos.z, dir.z, b.minz, b.maxz),
        ] {
            if d.abs() < 1e-6 {
                if origin < mn || origin > mx {
                    ok = false;
                    break;
                }
            } else {
                let mut t1 = (mn - origin) / d;
                let mut t2 = (mx - origin) / d;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    ok = false;
                    break;
                }
            }
        }
        if ok && tmax > 0.0 {
            let t = if tmin > 0.0 { tmin } else { 0.0 };
            if best.map(|(bt, _)| t < bt).unwrap_or(true) {
                best = Some((t, i));
            }
        }
    }
    best.map(|(_, i)| i)
}

impl CitySnapshot {
    pub fn tallest_label(&self) -> Option<(&str, f32)> {
        self.buildings
            .iter()
            .max_by(|a, b| a.height.partial_cmp(&b.height).unwrap())
            .map(|b| (b.label.as_str(), b.height))
    }
}

// ---------------------------------------------------------------- renderer

#[derive(Clone, Copy)]
struct CamVert {
    x: f32,
    y: f32,
    z: f32,
    uv: Option<(f32, f32)>,
}

struct Projector {
    center: Pos2,
    focal: f32,
    right: V3,
    up: V3,
    fwd: V3,
    pos: V3,
}

impl Projector {
    fn to_cam(&self, p: V3) -> CamVert {
        let rel = p.sub(self.pos);
        CamVert {
            x: rel.dot(self.right),
            y: rel.dot(self.up),
            z: rel.dot(self.fwd),
            uv: None,
        }
    }
    fn proj_cam(&self, x: f32, y: f32, z: f32) -> Pos2 {
        Pos2 {
            x: self.center.x + x * self.focal / z,
            y: self.center.y - y * self.focal / z,
        }
    }
    fn project(&self, p: V3) -> Option<Pos2> {
        let c = self.to_cam(p);
        if c.z <= 0.05 {
            None
        } else {
            Some(self.proj_cam(c.x, c.y, c.z))
        }
    }
    fn cam_z(&self, p: V3) -> f32 {
        self.to_cam(p).z
    }
}

fn clip_poly(poly: Vec<CamVert>, near: f32) -> Vec<CamVert> {
    if poly.is_empty() {
        return poly;
    }
    let mut out: Vec<CamVert> = Vec::new();
    let n = poly.len();
    let lerp = |a: CamVert, b: CamVert, t: f32| CamVert {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        z: a.z + (b.z - a.z) * t,
        uv: match (a.uv, b.uv) {
            (Some(u), Some(v)) => Some((u.0 + (v.0 - u.0) * t, u.1 + (v.1 - u.1) * t)),
            _ => None,
        },
    };
    for i in 0..n {
        let cur = poly[i];
        let prev = poly[(i + n - 1) % n];
        let cur_in = cur.z >= near;
        let prev_in = prev.z >= near;
        if cur_in != prev_in {
            let t = (near - prev.z) / (cur.z - prev.z);
            out.push(lerp(prev, cur, t));
        }
        if cur_in {
            out.push(cur);
        }
    }
    out
}

fn draw_poly(
    painter: &Painter,
    proj: &Projector,
    world_pts: &[V3],
    uvs: Option<&[(f32, f32)]>,
    fill: Color32,
    stroke: Option<Stroke>,
    texture: Option<TextureId>,
) {
    let mut cam_pts: Vec<CamVert> = world_pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut c = proj.to_cam(*p);
            if let Some(uv) = uvs {
                c.uv = Some(uv[i]);
            }
            c
        })
        .collect();
    cam_pts = clip_poly(cam_pts, 0.6);
    if cam_pts.len() < 3 {
        return;
    }
    let screen: Vec<Pos2> = cam_pts
        .iter()
        .map(|c| proj.proj_cam(c.x, c.y, c.z))
        .collect();
    if let Some(tex) = texture {
        let mut mesh = egui::epaint::Mesh::default();
        mesh.texture_id = tex;
        for (i, p) in screen.iter().enumerate() {
            let (u, v) = cam_pts[i].uv.unwrap_or((0.0, 0.0));
            mesh.vertices.push(egui::epaint::Vertex {
                pos: *p,
                uv: Pos2::new(u, v),
                color: Color32::WHITE,
            });
        }
        for i in 1..screen.len() - 1 {
            mesh.indices.push(0);
            mesh.indices.push(i as u32);
            mesh.indices.push((i + 1) as u32);
        }
        painter.add(Shape::mesh(mesh));
    } else {
        let st = stroke.unwrap_or_else(|| Stroke::NONE);
        painter.add(Shape::convex_polygon(screen.clone(), fill, st));
    }
}

fn draw_segment(painter: &Painter, proj: &Projector, a: V3, b: V3, stroke: Stroke) {
    let mut ca = proj.to_cam(a);
    let mut cb = proj.to_cam(b);
    let near = 0.6;
    if ca.z < near && cb.z < near {
        return;
    }
    let clamp_pt = |p: &mut CamVert, other: &CamVert| {
        if p.z < near {
            let t = (near - p.z) / (other.z - p.z).max(1e-5);
            p.x += (other.x - p.x) * t;
            p.y += (other.y - p.y) * t;
            p.z = near;
        }
    };
    clamp_pt(&mut ca, &cb.clone());
    clamp_pt(&mut cb, &ca.clone());
    let pa = proj.proj_cam(ca.x, ca.y, ca.z);
    let pb = proj.proj_cam(cb.x, cb.y, cb.z);
    painter.add(Shape::line(vec![pa, pb], stroke));
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn darken(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb(
        ((c.r() as f32 * f) as u16).min(255) as u8,
        ((c.g() as f32 * f) as u16).min(255) as u8,
        ((c.b() as f32 * f) as u16).min(255) as u8,
    )
}

struct RenderBox {
    minx: f32,
    maxx: f32,
    minz: f32,
    maxz: f32,
    height: f32,
    front: Color32,
    side: Color32,
    roof: Color32,
    front_tex: Option<TextureId>,
    east_tex: Option<TextureId>,
    crop: Option<[f32; 4]>,
    building: Option<usize>,
    seed: u64,
}

fn draw_sky(painter: &Painter, rect: Rect, atmo: &Atmosphere) {
    let day = atmo.daylight();
    let night = atmo.night();
    let dusk = atmo.dusk();
    // gradient bands, tinted by time of day (purple/gold at dusk)
    let mut top = mix_color(
        Color32::from_rgb(6, 8, 26),
        Color32::from_rgb(38, 92, 158),
        day,
    );
    top = mix_color(top, Color32::from_rgb(96, 52, 116), dusk * 0.5);
    let mut horizon = mix_color(
        Color32::from_rgb(16, 58, 84),
        Color32::from_rgb(150, 198, 222),
        day,
    );
    horizon = mix_color(horizon, Color32::from_rgb(255, 138, 76), dusk * 0.8);
    let bands = 40;
    let bh = rect.height() / bands as f32;
    for i in 0..bands {
        let t = i as f32 / bands as f32;
        let c = mix_color(top, horizon, t);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + i as f32 * bh),
                Vec2::new(rect.width(), bh + 1.0),
            ),
            0.0,
            c,
        );
    }
    // stars: night only, gently twinkling
    for i in 0..150u64 {
        let hx = hash64(i * 2654435761 + 97) % 10000;
        let hy = hash64(i * 40503 + 12345) % 6200;
        let x = rect.left() + hx as f32 / 10000.0 * rect.width();
        let y = rect.top() + hy as f32 / 10000.0 * rect.height() * 1.6;
        if y > rect.bottom() {
            continue;
        }
        let twinkle = 0.7 + 0.3 * ((atmo.time * 1.7 + i as f32 * 2.4).sin());
        let a = ((90.0 + (hash64(i * 77 + 3) % 150) as f32) * night * twinkle) as u8;
        if a < 6 {
            continue;
        }
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(1.6, 1.6)),
            0.0,
            Color32::from_rgba_unmultiplied(210, 235, 255, a),
        );
    }
    draw_clouds(painter, rect, atmo);
    draw_sun_moon(painter, rect, atmo);
    draw_shooting_star(painter, rect, atmo);
}

/// Soft drifting clouds, daylight only.
fn draw_clouds(painter: &Painter, rect: Rect, atmo: &Atmosphere) {
    let day = atmo.daylight();
    if day < 0.05 {
        return;
    }
    let tint = mix_color(
        Color32::from_rgb(206, 170, 172),
        Color32::from_rgb(244, 248, 252),
        day,
    );
    let span = rect.width() + 480.0;
    for i in 0..7u64 {
        let h = hash64(i * 7919 + 31);
        let y = rect.top() + rect.height() * (0.05 + (h % 26) as f32 / 100.0);
        let speed = 5.0 + ((h >> 8) % 9) as f32;
        let x = rect.left() - 240.0 + (atmo.time * speed + (h % 997) as f32 * 37.0) % span;
        let s = 0.75 + ((h >> 16) % 60) as f32 / 100.0;
        let a = (110.0 * day) as u8;
        let col = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), a);
        let blob = |dx: f32, dy: f32, rx: f32, ry: f32| {
            let mut pts: Vec<Pos2> = Vec::with_capacity(16);
            for k in 0..16 {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                pts.push(Pos2::new(
                    x + dx * s + a.cos() * rx * s,
                    y + dy * s + a.sin() * ry * s,
                ));
            }
            painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        };
        blob(0.0, 0.0, 62.0, 15.0);
        blob(-40.0, 6.0, 32.0, 11.0);
        blob(42.0, 5.0, 36.0, 12.0);
        blob(6.0, -9.0, 38.0, 13.0);
    }
}

/// Sun and moon arcing across the sky on opposite sides.
fn draw_sun_moon(painter: &Painter, rect: Rect, atmo: &Atmosphere) {
    let theta = (atmo.day_t - 0.25) * std::f32::consts::TAU;
    let (sn, cs) = (theta.sin(), theta.cos());
    let horizon_y = rect.top() + rect.height() * 0.60;
    let ref_h = rect.height();
    // sun
    if sn > -0.18 {
        let sx = rect.center().x + cs * rect.width() * 0.60;
        let sy = horizon_y - sn * ref_h * 0.55;
        let rad = (ref_h * 0.045).max(12.0);
        for (k, al) in [(3.4f32, 22u8), (2.2, 38), (1.5, 62)] {
            painter.circle_filled(
                Pos2::new(sx, sy),
                rad * k,
                Color32::from_rgba_unmultiplied(255, 190, 100, al),
            );
        }
        painter.circle_filled(Pos2::new(sx, sy), rad, Color32::from_rgb(255, 238, 200));
        painter.circle_filled(
            Pos2::new(sx, sy),
            rad * 0.8,
            Color32::from_rgb(255, 250, 232),
        );
    }
    // moon (opposite side of the sky, glow strongest at night)
    let ms = -sn;
    if ms > -0.18 {
        let mx = rect.center().x - cs * rect.width() * 0.60;
        let my = horizon_y - ms * ref_h * 0.55;
        let rad = (ref_h * 0.034).max(9.0);
        let vis = (0.30 + 0.70 * atmo.night()).min(1.0);
        for (k, al) in [(3.2f32, 18u8), (2.1, 30), (1.45, 48)] {
            painter.circle_filled(
                Pos2::new(mx, my),
                rad * k,
                Color32::from_rgba_unmultiplied(165, 195, 255, (al as f32 * vis) as u8),
            );
        }
        painter.circle_filled(Pos2::new(mx, my), rad, Color32::from_rgb(224, 232, 248));
        // craters
        painter.circle_filled(
            Pos2::new(mx - rad * 0.3, my - rad * 0.2),
            rad * 0.18,
            Color32::from_rgb(198, 208, 230),
        );
        painter.circle_filled(
            Pos2::new(mx + rad * 0.25, my + rad * 0.3),
            rad * 0.13,
            Color32::from_rgb(202, 212, 234),
        );
        painter.circle_filled(
            Pos2::new(mx + rad * 0.1, my - rad * 0.45),
            rad * 0.10,
            Color32::from_rgb(200, 210, 232),
        );
    }
}

/// An occasional meteor streak, deep night only.
fn draw_shooting_star(painter: &Painter, rect: Rect, atmo: &Atmosphere) {
    let night = atmo.night();
    if night < 0.45 {
        return;
    }
    let period = 6.5f32;
    let cyc = (atmo.time / period).floor() as u64;
    let phase = atmo.time / period - cyc as f32;
    if phase > 0.10 {
        return;
    }
    let h = hash64(cyc.wrapping_mul(3121).wrapping_add(7));
    let t = phase / 0.10;
    let x0 = rect.left() + rect.width() * (0.08 + (h % 84) as f32 / 100.0);
    let y0 = rect.top() + rect.height() * ((h >> 10) % 28) as f32 / 100.0;
    let dirx = if h % 2 == 0 { 1.0 } else { -1.0 };
    let len = rect.height() * 0.24;
    let hx = x0 + dirx * len * t;
    let hy = y0 + len * 0.42 * t;
    let a = ((1.0 - t) * 230.0 * night) as u8;
    painter.line_segment(
        [
            Pos2::new(hx - dirx * len * 0.30, hy - len * 0.42 * 0.30),
            Pos2::new(hx, hy),
        ],
        Stroke::new(
            1.8_f32,
            Color32::from_rgba_unmultiplied(222, 240, 255, a),
        ),
    );
    painter.circle_filled(
        Pos2::new(hx, hy),
        2.0,
        Color32::from_rgba_unmultiplied(255, 255, 255, a),
    );
}

const CAR_COLORS: [Color32; 4] = [
    Color32::from_rgb(120, 225, 255),
    Color32::from_rgb(255, 190, 90),
    Color32::from_rgb(240, 240, 245),
    Color32::from_rgb(255, 100, 90),
];

/// Small lights circulating the page-slab grid: the city has traffic.
/// Deterministic per car; beams only really show at night.
fn draw_traffic(painter: &Painter, proj: &Projector, atmo: &Atmosphere) {
    let half_w = PAGE_W * WORLD_SCALE / 2.0;
    let half_d = PAGE_H * WORLD_SCALE / 2.0;
    let night = atmo.night();
    let roads_x = [-24.0f32, 0.0, 24.0]; // lanes for cars moving along Z
    let roads_z = [-36.0f32, 0.0, 36.0]; // lanes for cars moving along X
    for i in 0..12u64 {
        let h = hash64(i.wrapping_mul(2654435761).wrapping_add(17));
        let along_x = h % 2 == 0;
        let dir = if h % 4 < 2 { 1.0 } else { -1.0 };
        let speed = 4.5 + ((h >> 16) % 45) as f32 * 0.12;
        let span = if along_x { half_w } else { half_d };
        let offset = ((h >> 24) % 1000) as f32 / 1000.0 * span * 2.0;
        let t = (atmo.time * speed + offset) % (span * 2.0);
        let along = dir * (t - span);
        let lane = if along_x {
            roads_z[((h >> 8) % 3) as usize]
        } else {
            roads_x[((h >> 12) % 3) as usize]
        };
        let center = if along_x {
            V3::new(along, 0.34, lane)
        } else {
            V3::new(lane, 0.34, along)
        };
        let fwd = if along_x {
            V3::new(dir, 0.0, 0.0)
        } else {
            V3::new(0.0, 0.0, dir)
        };
        let side = if along_x {
            V3::new(0.0, 0.0, 1.0)
        } else {
            V3::new(1.0, 0.0, 0.0)
        };
        let front = center.add(fwd.scale(1.0));
        let back = center.sub(fwd.scale(1.0));
        // headlight beam washing forward
        let beam_a = (12.0 + 42.0 * night) as u8;
        let b_end = front.add(fwd.scale(3.2));
        draw_poly(
            painter,
            proj,
            &[
                front.add(side.scale(0.16)),
                front.sub(side.scale(0.16)),
                b_end.sub(side.scale(0.85)),
                b_end.add(side.scale(0.85)),
            ],
            None,
            Color32::from_rgba_unmultiplied(255, 240, 190, beam_a),
            None,
            None,
        );
        // body
        draw_segment(
            painter,
            proj,
            back,
            front,
            Stroke::new(3.0_f32, CAR_COLORS[(h % 4) as usize]),
        );
        // headlight + tail-light chips
        let hp = |du: f32, dv: f32| front.add(fwd.scale(du)).add(side.scale(dv));
        draw_poly(
            painter,
            proj,
            &[hp(0.0, -0.28), hp(0.22, -0.16), hp(0.22, 0.16), hp(0.0, 0.28)],
            None,
            Color32::from_rgba_unmultiplied(255, 250, 214, 235),
            None,
            None,
        );
        let tp = |du: f32, dv: f32| back.add(fwd.scale(du)).add(side.scale(dv));
        draw_poly(
            painter,
            proj,
            &[tp(0.0, -0.2), tp(-0.18, -0.12), tp(-0.18, 0.12), tp(0.0, 0.2)],
            None,
            Color32::from_rgba_unmultiplied(255, 70, 60, 220),
            None,
            None,
        );
    }
}

/// Blinking aviation beacon on the tallest tower's roof.
fn draw_beacon(
    painter: &Painter,
    proj: &Projector,
    snap: &CitySnapshot,
    height_scale: f32,
    atmo: &Atmosphere,
) {
    if height_scale < 0.5 {
        return;
    }
    let Some(bi) = snap
        .buildings
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.height
                .partial_cmp(&b.1.height)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
    else {
        return;
    };
    let b = &snap.buildings[bi];
    let yt = b.height * height_scale;
    let c = V3::new(
        (b.minx + b.maxx) / 2.0,
        yt + 0.4,
        (b.minz + b.maxz) / 2.0,
    );
    let blink = ((atmo.time * 2.1).sin() * 0.5 + 0.5).powf(3.0);
    let a = (36.0 + 219.0 * blink) as u8;
    let dia = |r: f32| {
        [
            V3::new(c.x - r, c.y, c.z),
            V3::new(c.x, c.y, c.z - r),
            V3::new(c.x + r, c.y, c.z),
            V3::new(c.x, c.y, c.z + r),
        ]
    };
    draw_poly(
        painter,
        proj,
        &dia(1.5),
        None,
        Color32::from_rgba_unmultiplied(255, 90, 70, (a as f32 * 0.22) as u8),
        None,
        None,
    );
    draw_poly(
        painter,
        proj,
        &dia(0.55),
        None,
        Color32::from_rgba_unmultiplied(255, 80, 66, a),
        None,
        None,
    );
}

pub fn render_city(
    painter: &Painter,
    rect: Rect,
    snap: &CitySnapshot,
    cam: &Camera,
    height_scale: f32,
    atmo: &Atmosphere,
    selected_id: Option<u64>,
) {
    let selected_idx = selected_id
        .and_then(|id| snap.buildings.iter().position(|b| b.id == id));
    draw_sky(painter, rect, atmo);
    let day = atmo.daylight();
    let night = atmo.night();
    let fwd = cam.dir();
    let right = cam.right();
    let up = right.cross(fwd).norm();
    let focal = (rect.height() * 0.5) / (32.5f32.to_radians().tan());
    let proj = Projector {
        center: rect.center(),
        focal,
        right,
        up,
        fwd,
        pos: cam.pos,
    };

    let half_w = PAGE_W * WORLD_SCALE / 2.0;
    let half_d = PAGE_H * WORLD_SCALE / 2.0;

    // far ground plane (extends well past the horizon of the plane)
    draw_poly(
        painter,
        &proj,
        &[
            V3::new(-420.0, 0.0, -420.0),
            V3::new(420.0, 0.0, -420.0),
            V3::new(420.0, 0.0, 420.0),
            V3::new(-420.0, 0.0, 420.0),
        ],
        None,
        mix_color(
            Color32::from_rgb(9, 18, 32),
            Color32::from_rgb(28, 50, 68),
            day * 0.85,
        ),
        None,
        None,
    );
    // far grid
    let far_grid = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(70, 150, 190, 36));
    let mut g = -300.0f32;
    while g <= 300.0 {
        draw_segment(painter, &proj, V3::new(g, 0.02, -300.0), V3::new(g, 0.02, 300.0), far_grid);
        draw_segment(painter, &proj, V3::new(-300.0, 0.02, g), V3::new(300.0, 0.02, g), far_grid);
        g += 15.0;
    }
    // page slab
    let slab_y = 0.22;
    draw_poly(
        painter,
        &proj,
        &[
            V3::new(-half_w, slab_y, -half_d),
            V3::new(half_w, slab_y, -half_d),
            V3::new(half_w, slab_y, half_d),
            V3::new(-half_w, slab_y, half_d),
        ],
        None,
        mix_color(
            Color32::from_rgb(17, 40, 56),
            Color32::from_rgb(36, 74, 98),
            day * 0.85,
        ),
        None,
        None,
    );
    draw_poly(
        painter,
        &proj,
        &[
            V3::new(-half_w, slab_y, half_d),
            V3::new(half_w, slab_y, half_d),
            V3::new(half_w, 0.0, half_d),
            V3::new(-half_w, 0.0, half_d),
        ],
        None,
        mix_color(
            Color32::from_rgb(11, 30, 44),
            Color32::from_rgb(26, 56, 76),
            day * 0.85,
        ),
        None,
        None,
    );
    let border = Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(110, 225, 255, 200));
    let corners = [
        V3::new(-half_w, slab_y + 0.02, -half_d),
        V3::new(half_w, slab_y + 0.02, -half_d),
        V3::new(half_w, slab_y + 0.02, half_d),
        V3::new(-half_w, slab_y + 0.02, half_d),
    ];
    for i in 0..4 {
        draw_segment(painter, &proj, corners[i], corners[(i + 1) % 4], border);
    }
    // page grid (every 80 page-pixels)
    let step = 80.0 * WORLD_SCALE;
    let grid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(90, 200, 230, 58));
    let mut gx = -half_w + step;
    while gx < half_w - 0.1 {
        draw_segment(
            painter,
            &proj,
            V3::new(gx, slab_y + 0.02, -half_d),
            V3::new(gx, slab_y + 0.02, half_d),
            grid_stroke,
        );
        gx += step;
    }
    let mut gz = -half_d + step;
    while gz < half_d - 0.1 {
        draw_segment(
            painter,
            &proj,
            V3::new(-half_w, slab_y + 0.02, gz),
            V3::new(half_w, slab_y + 0.02, gz),
            grid_stroke,
        );
        gz += step;
    }

    // street traffic (drawn before the boxes so towers occlude it)
    draw_traffic(painter, &proj, atmo);

    // assemble boxes
    let mut boxes: Vec<RenderBox> = Vec::new();
    for (i, b) in snap.buildings.iter().enumerate() {
        let idx = i % 6;
        let roof = mix_color(b.bg, ROOF_COLORS[idx], smoothstep(0.55, 1.0, height_scale));
        boxes.push(RenderBox {
            minx: b.minx,
            maxx: b.maxx,
            minz: b.minz,
            maxz: b.maxz,
            height: b.height,
            front: b.accent.unwrap_or(FRONT_COLORS[idx]),
            side: SIDE_COLORS[idx],
            roof,
            front_tex: b
                .facade
                .as_ref()
                .map(|t| t.id())
                .or_else(|| b.texture.as_ref().map(|t| t.id())),
            east_tex: b.texture.as_ref().map(|t| t.id()),
            crop: b.crop,
            building: Some(i),
            seed: b.seed,
        });
    }
    for d in &snap.deco {
        let idx = (d.seed % 6) as usize;
        boxes.push(RenderBox {
            minx: d.minx,
            maxx: d.maxx,
            minz: d.minz,
            maxz: d.maxz,
            height: d.height,
            front: darken(FRONT_COLORS[idx], 0.55),
            side: darken(SIDE_COLORS[idx], 0.55),
            roof: darken(ROOF_COLORS[idx], 0.6),
            front_tex: None,
            east_tex: None,
            crop: None,
            building: None,
            seed: d.seed,
        });
    }
    boxes.sort_by(|a, b| {
        let ca = V3::new((a.minx + a.maxx) / 2.0, a.height / 2.0, (a.minz + a.maxz) / 2.0);
        let cb = V3::new((b.minx + b.maxx) / 2.0, b.height / 2.0, (b.minz + b.maxz) / 2.0);
        let da = cam.pos.sub(ca).dot(cam.pos.sub(ca));
        let db = cam.pos.sub(cb).dot(cam.pos.sub(cb));
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });

    let uv_rect: [(f32, f32); 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

    for bx in &boxes {
        let yt = bx.height * height_scale;
        let (x0, x1, z0, z1) = (bx.minx, bx.maxx, bx.minz, bx.maxz);
        let centroid = V3::new((x0 + x1) / 2.0, yt / 2.0, (z0 + z1) / 2.0);
        // faces: (points, normal, color, use_texture)
        let faces: [(Vec<V3>, V3, Color32, bool); 5] = [
            (
                vec![
                    V3::new(x0, yt, z1),
                    V3::new(x1, yt, z1),
                    V3::new(x1, 0.0, z1),
                    V3::new(x0, 0.0, z1),
                ],
                V3::new(0.0, 0.0, 1.0),
                bx.front,
                bx.front_tex.is_some(),
            ),
            (
                vec![
                    V3::new(x1, yt, z1),
                    V3::new(x1, yt, z0),
                    V3::new(x1, 0.0, z0),
                    V3::new(x1, 0.0, z1),
                ],
                V3::new(1.0, 0.0, 0.0),
                bx.side,
                bx.east_tex.is_some(),
            ),
            (
                vec![
                    V3::new(x1, yt, z0),
                    V3::new(x0, yt, z0),
                    V3::new(x0, 0.0, z0),
                    V3::new(x1, 0.0, z0),
                ],
                V3::new(0.0, 0.0, -1.0),
                bx.side,
                false,
            ),
            (
                vec![
                    V3::new(x0, yt, z0),
                    V3::new(x0, yt, z1),
                    V3::new(x0, 0.0, z1),
                    V3::new(x0, 0.0, z0),
                ],
                V3::new(-1.0, 0.0, 0.0),
                darken(bx.side, 0.8),
                false,
            ),
            (
                vec![
                    V3::new(x0, yt, z0),
                    V3::new(x1, yt, z0),
                    V3::new(x1, yt, z1),
                    V3::new(x0, yt, z1),
                ],
                V3::new(0.0, 1.0, 0.0),
                bx.roof,
                false,
            ),
        ];
        let edge = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(8, 14, 22, 160));
        let mut visible_faces: Vec<usize> = Vec::new();
        for (fi, (pts, normal, color, use_tex)) in faces.iter().enumerate() {
            let fc = pts.iter().fold(V3::new(0.0, 0.0, 0.0), |a, p| a.add(*p)).scale(0.25);
            let facing = normal.dot(cam.pos.sub(fc));
            if facing <= 0.0 {
                continue;
            }
            visible_faces.push(fi);
            if fi < 4 && yt < 0.04 {
                continue;
            }
            let _ = use_tex;
            let tex = match fi {
                0 => bx.front_tex,
                1 => bx.east_tex,
                _ => None,
            };
            let stroke = if fi == 4 {
                Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(120, 230, 255, 170))
            } else {
                edge
            };
            let crop_uv = bx.crop.map(|[u0, v0, u1, v1]| {
                [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
            });
            let face_uv = if (fi == 0 || fi == 1) && crop_uv.is_some() {
                crop_uv.as_ref()
            } else {
                Some(&uv_rect)
            };
            draw_poly(
                painter,
                &proj,
                pts,
                if tex.is_some() {
                    face_uv.map(|u| u.as_slice())
                } else {
                    None
                },
                *color,
                Some(stroke),
                tex,
            );
        }
        let _ = centroid;

        // windows on the side faces (never over city text / pictures)
        if height_scale > 0.45 && yt > 1.2 {
            let is_text_b = bx.building.map(|i| snap.buildings[i].is_text).unwrap_or(false);
            let has_pic = bx.front_tex.is_some();
            // (face index, origin, u-dir, u-len, skip?) face: 0 front,1 east,2 back,3 west
            for fi in 0..4usize {
                if !visible_faces.contains(&fi) {
                    continue;
                }
                let skip = (fi == 0 && (is_text_b || has_pic)) || (fi == 1 && bx.east_tex.is_some());
                if skip {
                    continue;
                }
                let (origin, udir, ulen, nrm): (V3, V3, f32, V3) = match fi {
                    0 => (V3::new(x0, 0.0, z1), V3::new(1.0, 0.0, 0.0), x1 - x0, V3::new(0.0, 0.0, 1.0)),
                    1 => (V3::new(x1, 0.0, z1), V3::new(0.0, 0.0, -1.0), z1 - z0, V3::new(1.0, 0.0, 0.0)),
                    2 => (V3::new(x1, 0.0, z0), V3::new(-1.0, 0.0, 0.0), x1 - x0, V3::new(0.0, 0.0, -1.0)),
                    _ => (V3::new(x0, 0.0, z0), V3::new(0.0, 0.0, 1.0), z1 - z0, V3::new(-1.0, 0.0, 0.0)),
                };
                let base = origin.add(nrm.scale(0.03));
                let mut cols = ((ulen / 1.5).floor() as i32).clamp(1, 16);
                let mut rows = ((yt / 1.8).floor() as i32).clamp(1, 20);
                while cols * rows > 130 && rows > 1 {
                    rows -= 1;
                }
                while cols * rows > 130 && cols > 1 {
                    cols -= 1;
                }
                let cw = ulen / cols as f32;
                let ch = yt / rows as f32;
                for r in 0..rows {
                    for cidx in 0..cols {
                        let hv = hash64(bx.seed ^ ((fi as u64) * 1315423911) ^ ((cidx as u64) * 2654435761) ^ ((r as u64) * 40503));
                        // more windows lit at night; a few switch every 2 s
                        let lit_p = 14 + (66.0 * night) as u64;
                        let flip = hash64(
                            hv ^ ((atmo.time * 0.5) as u64).wrapping_mul(0x9e3779b97f4a7c15),
                        ) % 100
                            < 5;
                        let lit = (hv % 100 < lit_p) != flip;
                        let day_win = mix_color(
                            Color32::from_rgb(12, 30, 48),
                            Color32::from_rgb(92, 134, 170),
                            day * 0.7,
                        );
                        let la = (115.0 + 140.0 * night) as u8;
                        let col = if lit {
                            if hv % 7 == 0 {
                                Color32::from_rgba_unmultiplied(140, 230, 250, la)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 205, 130, la)
                            }
                        } else {
                            day_win
                        };
                        let m = 0.30;
                        let u0 = (cidx as f32 + m) * cw;
                        let u1 = (cidx as f32 + 1.0 - m) * cw;
                        let v0 = (r as f32 + m) * ch;
                        let v1 = (r as f32 + 1.0 - m) * ch;
                        let p = |u: f32, v: f32| base.add(udir.scale(u)).add(V3::new(0.0, v, 0.0));
                        draw_poly(painter, &proj, &[p(u0, v0), p(u1, v0), p(u1, v1), p(u0, v1)], None, col, None, None);
                    }
                }
            }
        }

        // Editorial towers get rooftop masts/crowns proportional to height so
        // text architecture reads differently from image facades.
        if let Some(bi) = bx.building {
            if snap.buildings[bi].is_text && height_scale > 0.55 && yt > 4.0 {
                let cx = (x0 + x1) / 2.0;
                let cz = (z0 + z1) / 2.0;
                let mast = (yt * 0.11).clamp(0.7, 3.6);
                let crown_col = if Some(bi) == selected_idx {
                    Color32::from_rgb(255, 215, 120)
                } else {
                    Color32::from_rgba_unmultiplied(160, 235, 250, 210)
                };
                let stroke = Stroke::new(1.6_f32, crown_col);
                draw_segment(painter, &proj, V3::new(cx, yt, cz), V3::new(cx, yt + mast, cz), stroke);
                let arm = ((x1 - x0).min(z1 - z0) * 0.18).clamp(0.12, 0.55);
                draw_segment(
                    painter,
                    &proj,
                    V3::new(cx - arm, yt + mast * 0.72, cz),
                    V3::new(cx + arm, yt + mast * 0.72, cz),
                    stroke,
                );
                if yt > 10.0 {
                    let off = arm * 0.8;
                    draw_segment(
                        painter,
                        &proj,
                        V3::new(cx, yt, cz - off),
                        V3::new(cx, yt + mast * 0.5, cz - off),
                        stroke,
                    );
                    draw_segment(
                        painter,
                        &proj,
                        V3::new(cx, yt, cz + off),
                        V3::new(cx, yt + mast * 0.5, cz + off),
                        stroke,
                    );
                }
            }
        }

        // Highlight the building corresponding to the selected page element.
        if bx.building.is_some() && bx.building == selected_idx {
            let hi = Stroke::new(2.4_f32, Color32::from_rgb(255, 205, 90));
            let corners = [
                (x0, z0),
                (x0, z1),
                (x1, z1),
                (x1, z0),
            ];
            for (i, (cx, cz)) in corners.iter().enumerate() {
                let a = V3::new(*cx, 0.0, *cz);
                let b = V3::new(*cx, yt + 0.02, *cz);
                draw_segment(painter, &proj, a, b, hi);
                let (nx, nz) = corners[(i + 1) % 4];
                draw_segment(
                    painter,
                    &proj,
                    V3::new(*cx, yt + 0.02, *cz),
                    V3::new(nx, yt + 0.02, nz),
                    hi,
                );
            }
            let top = V3::new((x0 + x1) / 2.0, yt + 1.3, (z0 + z1) / 2.0);
            if let Some(sp) = proj.project(top) {
                let label = &snap.buildings[selected_idx.unwrap()].label;
                painter.text(
                    sp + Vec2::new(0.0, -12.0),
                    Align2::CENTER_CENTER,
                    format!("> {label}"),
                    FontId::proportional(11.0),
                    Color32::from_rgb(255, 220, 130),
                );
            }
        }

    }

    draw_beacon(painter, &proj, snap, height_scale, atmo);

    // floating nameplates (skipped when a taller tower hides the roof)
    for (bi, b) in snap.buildings.iter().enumerate() {
        let yt = b.height * height_scale;
        let c = V3::new((b.minx + b.maxx) / 2.0, yt + 2.6, (b.minz + b.maxz) / 2.0);
        let cz = proj.cam_z(c);
        if !(1.0..140.0).contains(&cz) {
            continue;
        }
        let occluded = snap.buildings.iter().enumerate().any(|(oi, o)| {
            if oi == bi || o.height * height_scale <= yt {
                return false;
            }
            // slab test: segment cam.pos -> c vs o's footprint
            let lo = cam.pos;
            let d = c.sub(lo);
            let (mut tmin, mut tmax) = (0.02f32, 0.98f32);
            let slabs = [(lo.x, d.x, o.minx, o.maxx), (lo.z, d.z, o.minz, o.maxz)];
            for (origin, dir, mn, mx) in slabs {
                if dir.abs() < 1e-6 {
                    if origin < mn || origin > mx {
                        return false;
                    }
                } else {
                    let mut t1 = (mn - origin) / dir;
                    let mut t2 = (mx - origin) / dir;
                    if t1 > t2 {
                        std::mem::swap(&mut t1, &mut t2);
                    }
                    tmin = tmin.max(t1);
                    tmax = tmax.min(t2);
                    if tmin > tmax {
                        return false;
                    }
                }
            }
            let tm = (tmin + tmax) / 2.0;
            lo.y + d.y * tm < o.height * height_scale
        });
        if occluded {
            continue;
        }
        if let Some(sp) = proj.project(c) {
            if sp.x < rect.left() - 60.0 || sp.x > rect.right() + 60.0 || sp.y < rect.top() - 20.0 || sp.y > rect.bottom() + 20.0 {
                continue;
            }
            let size = if cz < 42.0 { 12.0 } else { 10.0 };
            painter.text(
                sp + Vec2::new(1.0, 1.0),
                Align2::CENTER_CENTER,
                &b.label,
                FontId::proportional(size),
                Color32::from_rgba_unmultiplied(0, 0, 0, 170),
            );
            painter.text(
                sp,
                Align2::CENTER_CENTER,
                &b.label,
                FontId::proportional(size),
                Color32::from_rgba_unmultiplied(190, 235, 255, 235),
            );
        }
    }
}
