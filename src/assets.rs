//! Procedurally drawn image assets (no external files needed) plus decoding
//! for images the user drops onto the page.

use egui::{Color32, ColorImage};

pub struct BuiltinAsset {
    pub name: &'static str,
    pub image: ColorImage,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Color32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize, bg: Color32) -> Self {
        Self {
            w,
            h,
            px: vec![bg; w * h],
        }
    }
    pub fn set(&mut self, x: i32, y: i32, c: Color32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }
    pub fn rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Color32) {
        self.rect(x, y, w, t, c);
        self.rect(x, y + h - t, w, t, c);
        self.rect(x, y, t, h, c);
        self.rect(x + w - t, y, t, h, c);
    }
    pub fn circle(&mut self, cx: i32, cy: i32, r: i32, c: Color32) {
        for yy in cy - r..=cy + r {
            for xx in cx - r..=cx + r {
                let dx = xx - cx;
                let dy = yy - cy;
                if dx * dx + dy * dy <= r * r {
                    self.set(xx, yy, c);
                }
            }
        }
    }
    pub fn circle_outline(&mut self, cx: i32, cy: i32, r: i32, t: i32, c: Color32) {
        let outer = r + t;
        for yy in cy - outer..=cy + outer {
            for xx in cx - outer..=cx + outer {
                let d2 = (xx - cx) * (xx - cx) + (yy - cy) * (yy - cy);
                if d2 <= outer * outer && d2 >= r * r {
                    self.set(xx, yy, c);
                }
            }
        }
    }
    pub fn ellipse(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: Color32) {
        for yy in cy - ry..=cy + ry {
            for xx in cx - rx..=cx + rx {
                let dx = xx - cx;
                let dy = yy - cy;
                let v = (dx * dx) as f64 / (rx * rx) as f64
                    + (dy * dy) as f64 / (ry * ry) as f64;
                if v <= 1.0 {
                    self.set(xx, yy, c);
                }
            }
        }
    }
    pub fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, t: i32, c: Color32) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.rect(x0 - t / 2, y0 - t / 2, t, t, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
    pub fn triangle(&mut self, ax: i32, ay: i32, bx: i32, by: i32, cx: i32, cy: i32, c: Color32) {
        let minx = ax.min(bx).min(cx);
        let maxx = ax.max(bx).max(cx);
        let miny = ay.min(by).min(cy);
        let maxy = ay.max(by).max(cy);
        let area2 = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if area2 == 0 {
            return;
        }
        for yy in miny..=maxy {
            for xx in minx..=maxx {
                let w0 = (bx - xx) * (cy - yy) - (by - yy) * (cx - xx);
                let w1 = (cx - xx) * (ay - yy) - (cy - yy) * (ax - xx);
                let w2 = (ax - xx) * (by - yy) - (ay - yy) * (bx - xx);
                let inside = (area2 > 0 && w0 >= 0 && w1 >= 0 && w2 >= 0)
                    || (area2 < 0 && w0 <= 0 && w1 <= 0 && w2 <= 0);
                if inside {
                    self.set(xx, yy, c);
                }
            }
        }
    }
    pub fn text(&mut self, mut x: i32, y: i32, scale: i32, c: Color32, s: &str) {
        for ch in s.chars() {
            for (row, bits) in glyph(ch).iter().enumerate() {
                let chars: Vec<char> = bits.chars().collect();
                for (col, b) in chars.iter().enumerate() {
                    if *b == '1' {
                        self.rect(
                            x + col as i32 * scale,
                            y + row as i32 * scale,
                            scale,
                            scale,
                            c,
                        );
                    }
                }
            }
            x += 6 * scale;
        }
    }
    pub fn text_width(s: &str, scale: i32) -> i32 {
        if s.is_empty() {
            0
        } else {
            s.chars().count() as i32 * 6 * scale - scale
        }
    }
    pub fn into_image(self) -> ColorImage {
        ColorImage {
            size: [self.w, self.h],
            pixels: self.px,
        }
    }
}

fn glyph(ch: char) -> [&'static str; 7] {
    match ch.to_ascii_uppercase() {
        'A' => ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
        'B' => ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
        'C' => ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
        'D' => ["11100", "10010", "10001", "10001", "10001", "10010", "11100"],
        'E' => ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
        'F' => ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
        'G' => ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
        'H' => ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
        'I' => ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
        'J' => ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
        'K' => ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
        'L' => ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
        'M' => ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
        'N' => ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
        'O' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        'P' => ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
        'Q' => ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
        'R' => ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
        'S' => ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
        'T' => ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
        'U' => ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
        'V' => ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
        'W' => ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
        'X' => ["10001", "01010", "00100", "00100", "00100", "01010", "10001"],
        'Y' => ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
        'Z' => ["11111", "00010", "00100", "01000", "10000", "10000", "11111"],
        '0' => ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
        '1' => ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => ["01110", "10001", "00001", "00110", "01000", "10000", "11111"],
        '3' => ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        '!' => ["00100", "00100", "00100", "00100", "00100", "00000", "00100"],
        '?' => ["01110", "10001", "00001", "00110", "00100", "00000", "00100"],
        '.' => ["00000", "00000", "00000", "00000", "00000", "00000", "00100"],
        ',' => ["00000", "00000", "00000", "00000", "00100", "00100", "01000"],
        '\'' => ["00100", "00100", "01000", "00000", "00000", "00000", "00000"],
        ':' => ["00000", "00100", "00000", "00000", "00000", "00100", "00000"],
        '-' => ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
        '%' => ["11001", "11010", "00010", "00100", "01000", "01011", "10011"],
        '/' => ["00001", "00010", "00010", "00100", "01000", "01000", "10000"],
        _ => ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
    }
}

fn shade(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb(
        ((c.r() as f32 * f) as i32).clamp(0, 255) as u8,
        ((c.g() as f32 * f) as i32).clamp(0, 255) as u8,
        ((c.b() as f32 * f) as i32).clamp(0, 255) as u8,
    )
}

fn gray(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

/// Asset 0: an old TV full of static, with an eye staring out.
fn static_eye() -> Canvas {
    let mut rng = Rng(0x5eed_0001);
    let mut c = Canvas::new(480, 320, Color32::from_rgb(13, 14, 24));
    // TV body
    c.rect(62, 58, 356, 222, Color32::from_rgb(38, 34, 48));
    c.rect(62, 58, 356, 10, Color32::from_rgb(72, 64, 92));
    // screen with static
    for y in 80..244 {
        for x in 82..372 {
            let r = rng.below(100);
            let col = if r < 42 {
                shade(gray(150), 0.55 + rng.below(70) as f32 / 100.0)
            } else if r < 50 {
                Color32::from_rgb(40, 120, 140)
            } else {
                Color32::from_rgb(16, 18, 28)
            };
            c.set(x, y, col);
        }
    }
    // the eye
    c.ellipse(227, 162, 118, 58, Color32::from_rgb(232, 236, 240));
    c.ellipse(227, 162, 118, 58, Color32::from_rgb(232, 236, 240));
    c.circle_outline(227, 162, 40, 7, Color32::from_rgb(20, 160, 190));
    c.circle(227, 162, 34, Color32::from_rgb(30, 170, 200));
    c.circle(227, 162, 16, Color32::from_rgb(6, 6, 10));
    c.circle(220, 152, 6, Color32::from_rgb(255, 255, 255));
    // scanlines
    for y in (80..244).step_by(4) {
        for x in 82..372 {
            c.set(x, y, Color32::from_rgb(0, 0, 0));
        }
    }
    // knobs + speaker slits
    c.circle(396, 100, 11, Color32::from_rgb(150, 150, 165));
    c.circle(396, 140, 11, Color32::from_rgb(120, 120, 135));
    for i in 0..5 {
        c.rect(386, 176 + i * 14, 44, 5, Color32::from_rgb(18, 16, 24));
    }
    // antenna + legs
    c.line(240, 58, 150, 8, 3, Color32::from_rgb(180, 185, 200));
    c.line(240, 58, 336, 14, 3, Color32::from_rgb(180, 185, 200));
    c.circle(150, 8, 5, Color32::from_rgb(230, 90, 90));
    c.circle(336, 14, 5, Color32::from_rgb(230, 90, 90));
    c.line(120, 280, 92, 306, 5, Color32::from_rgb(90, 85, 110));
    c.line(360, 280, 392, 306, 5, Color32::from_rgb(90, 85, 110));
    // overlays
    c.circle(26, 24, 7, Color32::from_rgb(255, 60, 60));
    c.text(42, 14, 3, Color32::from_rgb(255, 90, 90), "REC");
    let live = "LIVE";
    c.text(480 - 18 - Canvas::text_width(live, 3), 14, 3, Color32::from_rgb(120, 230, 255), live);
    let msg = "DO NOT ADJUST YOUR SET";
    c.text((480 - Canvas::text_width(msg, 2)) / 2, 290, 2, Color32::from_rgb(150, 160, 190), msg);
    c
}

/// Asset 1: a vinyl record with a crack, needle down, one groove only.
fn pressed_record() -> Canvas {
    let mut c = Canvas::new(480, 320, Color32::from_rgb(24, 20, 30));
    // backdrop glow
    c.circle(225, 160, 140, Color32::from_rgb(38, 30, 44));
    // vinyl
    c.circle(225, 160, 128, Color32::from_rgb(10, 10, 13));
    for r in (52..126).step_by(7) {
        let col = if r % 21 == 0 {
            Color32::from_rgb(58, 58, 70)
        } else {
            Color32::from_rgb(30, 30, 40)
        };
        c.circle_outline(225, 160, r, 2, col);
    }
    // sheen arc
    for i in 0..90 {
        let a = (210.0 + i as f64 * 0.9).to_radians();
        let x = 225.0 + a.cos() * 105.0;
        let y = 160.0 + a.sin() * 105.0 * 0.98;
        c.rect(x as i32 - 3, y as i32 - 3, 7, 7, Color32::from_rgb(95, 100, 120));
    }
    // label + spindle hole
    c.circle(225, 160, 44, Color32::from_rgb(214, 44, 44));
    c.circle(225, 160, 44, Color32::from_rgb(214, 44, 44));
    c.circle_outline(225, 160, 36, 2, Color32::from_rgb(160, 24, 24));
    c.circle(225, 160, 9, Color32::from_rgb(238, 232, 214));
    // crack running to the label
    let crack = [(342, 96), (312, 118), (288, 128), (268, 140), (248, 152)];
    for w in crack.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, 3, Color32::from_rgb(240, 240, 245));
    }
    c.line(312, 118, 296, 142, 2, Color32::from_rgb(240, 240, 245));
    // tonearm
    c.line(428, 30, 316, 108, 7, Color32::from_rgb(170, 172, 185));
    c.rect(302, 100, 26, 18, Color32::from_rgb(90, 90, 105));
    c.circle(428, 30, 12, Color32::from_rgb(70, 70, 85));
    // speech bubble
    c.rect(292, 18, 182, 56, Color32::from_rgb(238, 234, 222));
    c.triangle(322, 74, 352, 74, 332, 98, Color32::from_rgb(238, 234, 222));
    c.text(304, 32, 2, Color32::from_rgb(22, 20, 26), "JUST LIKE TV!");
    // caption
    c.text(20, 288, 3, Color32::from_rgb(255, 204, 92), "ONE GROOVE");
    // music notes
    c.circle(424, 268, 9, Color32::from_rgb(255, 204, 92));
    c.line(432, 268, 432, 224, 3, Color32::from_rgb(255, 204, 92));
    c.circle(452, 278, 8, Color32::from_rgb(255, 204, 92));
    c.line(459, 278, 459, 238, 3, Color32::from_rgb(255, 204, 92));
    c.rect(432, 224, 27, 8, Color32::from_rgb(255, 204, 92));
    c
}

/// Asset 2: left, an actual rocket launch; right, the couch where the
/// reaction happens.
fn launch_vs_couch() -> Canvas {
    let mut rng = Rng(0x5eed_0002);
    let mut c = Canvas::new(480, 320, Color32::from_rgb(12, 16, 34));
    // stars (left half)
    for _ in 0..260 {
        let x = rng.below(240) as i32;
        let y = rng.below(250) as i32;
        c.set(x, y, Color32::from_rgb(200, 220, 255));
    }
    // split wall (right half: living room)
    c.rect(240, 0, 240, 320, Color32::from_rgb(58, 42, 56));
    c.rect(240, 252, 240, 68, Color32::from_rgb(74, 50, 38));
    // little TV showing static, top right
    c.rect(362, 26, 96, 70, Color32::from_rgb(20, 18, 26));
    for y in 34..88 {
        for x in 370..450 {
            if rng.chance(45) {
                c.set(x, y, gray(120 + rng.below(100) as u8));
            }
        }
    }
    // couch silhouette
    let couch = Color32::from_rgb(30, 22, 36);
    c.rect(286, 206, 168, 58, couch); // back
    c.rect(272, 232, 34, 58, couch); // arms
    c.rect(434, 232, 34, 58, couch);
    c.rect(292, 250, 160, 32, Color32::from_rgb(44, 32, 52)); // seat cushions
    c.line(372, 250, 372, 282, 2, Color32::from_rgb(20, 15, 26));
    c.rect(292, 282, 160, 12, Color32::from_rgb(22, 16, 28));
    // viewer: head + shoulders over the back of the couch
    c.circle(372, 198, 16, Color32::from_rgb(214, 170, 140));
    c.rect(350, 214, 44, 16, Color32::from_rgb(40, 52, 84));
    c.text(258, 150, 2, Color32::from_rgb(240, 238, 230), "THE REACTION");
    // rocket
    let body = Color32::from_rgb(236, 238, 242);
    c.rect(96, 96, 34, 110, body);
    c.triangle(96, 98, 130, 98, 113, 44, Color32::from_rgb(214, 44, 44));
    c.circle(113, 128, 11, Color32::from_rgb(40, 170, 210));
    c.circle_outline(113, 128, 13, 2, Color32::from_rgb(90, 95, 110));
    c.rect(104, 158, 18, 8, Color32::from_rgb(214, 44, 44));
    c.triangle(96, 206, 96, 236, 74, 236, Color32::from_rgb(214, 44, 44));
    c.triangle(130, 206, 130, 236, 152, 236, Color32::from_rgb(214, 44, 44));
    // flame + smoke
    c.triangle(103, 206, 123, 206, 113, 262, Color32::from_rgb(255, 150, 40));
    c.triangle(107, 206, 119, 206, 113, 240, Color32::from_rgb(255, 224, 120));
    for &(x, y, r) in &[(96, 272, 13), (122, 278, 15), (84, 284, 10), (138, 286, 10), (113, 290, 17)] {
        c.circle(x, y, r, Color32::from_rgb(150, 155, 170));
    }
    // launch tower
    c.rect(162, 70, 8, 190, Color32::from_rgb(120, 124, 140));
    for y in (80..250).step_by(26) {
        c.rect(140, y, 42, 5, Color32::from_rgb(120, 124, 140));
    }
    c.line(140, 260, 182, 260, 4, Color32::from_rgb(120, 124, 140));
    // captions
    c.text(34, 296, 2, Color32::from_rgb(255, 204, 92), "ACTUAL PHYSICS");
    c
}

/// Asset 3: a broadsheet front page.
fn broadsheet() -> Canvas {
    let mut rng = Rng(0x5eed_0003);
    let paper = Color32::from_rgb(232, 221, 194);
    let mut c = Canvas::new(480, 320, paper);
    let ink = Color32::from_rgb(24, 22, 20);
    // speckles
    for _ in 0..500 {
        let x = rng.below(480) as i32;
        let y = rng.below(320) as i32;
        c.set(x, y, shade(paper, 0.9));
    }
    // masthead
    let mast = "THE DAILY SIGNAL";
    let s = 4;
    c.text((480 - Canvas::text_width(mast, s)) / 2, 16, s, ink, mast);
    c.rect(24, 58, 432, 4, ink);
    c.rect(24, 66, 432, 2, ink);
    // banner
    let extra = "EXTRA! EXTRA!";
    c.text((480 - Canvas::text_width(extra, 3)) / 2, 80, 3, Color32::from_rgb(178, 30, 30), extra);
    // photo box with a launch silhouette
    c.rect(28, 122, 150, 110, Color32::from_rgb(16, 22, 44));
    for _ in 0..60 {
        c.set(28 + rng.below(150) as i32, 122 + rng.below(60) as i32, Color32::from_rgb(200, 220, 255));
    }
    c.triangle(88, 150, 116, 150, 102, 118, Color32::from_rgb(214, 44, 44));
    c.rect(88, 150, 28, 44, Color32::from_rgb(236, 238, 242));
    c.triangle(92, 194, 112, 194, 102, 216, Color32::from_rgb(255, 150, 40));
    c.rect(28, 232, 150, 10, Color32::from_rgb(190, 178, 150));
    // text columns (bars)
    let col = |c: &mut Canvas, x: i32, y: i32, w: i32, rows: i32, rng: &mut Rng| {
        for r in 0..rows {
            let ww = w - rng.below((w / 3).max(1) as u64) as i32;
            c.rect(x, y + r * 9, ww, 3, Color32::from_rgb(105, 98, 84));
        }
    };
    col(&mut c, 194, 122, 128, 13, &mut rng);
    col(&mut c, 334, 122, 122, 13, &mut rng);
    col(&mut c, 28, 252, 150, 6, &mut rng);
    col(&mut c, 194, 252, 128, 6, &mut rng);
    // red stamp
    c.circle_outline(408, 272, 34, 3, Color32::from_rgb(178, 30, 30));
    c.circle_outline(408, 272, 30, 1, Color32::from_rgb(178, 30, 30));
    c.text(402, 252, 6, Color32::from_rgb(178, 30, 30), "!");
    let foot = "WONDER, AS REPORTED";
    c.text((480 - Canvas::text_width(foot, 2)) / 2, 296, 2, ink, foot);
    c
}

/// Asset 4: a synthwave sunset over a grid boulevard.
fn sunset_boulevard() -> Canvas {
    let mut rng = Rng(0x5eed_0004);
    let mut c = Canvas::new(480, 320, Color32::from_rgb(24, 12, 44));
    // sky bands: deep purple → magenta → orange → gold
    for &(y, h, col) in &[
        (0usize, 60usize, Color32::from_rgb(24, 12, 44)),
        (60, 60, Color32::from_rgb(66, 22, 84)),
        (120, 50, Color32::from_rgb(148, 40, 92)),
        (170, 40, Color32::from_rgb(224, 84, 70)),
        (210, 30, Color32::from_rgb(255, 158, 74)),
    ] {
        c.rect(0, y as i32, 480, h as i32, col);
    }
    // sun with retro slits (bottom half sinks behind the ground)
    c.circle(240, 196, 74, Color32::from_rgb(255, 214, 120));
    for i in 0..6 {
        let t = i as f32 / 6.0;
        let y = 204 + i * 11;
        let th = (3.0 + t * 6.0) as i32;
        // clip each slit to the sun disc
        let dy = y + th / 2 - 196;
        let half = ((74 * 74 - dy * dy).max(0) as f32).sqrt() as i32;
        if half > 0 {
            c.rect(240 - half, y, half * 2, th, Color32::from_rgb(224, 84, 70));
        }
    }
    // skyline silhouette with lit windows
    let dark = Color32::from_rgb(30, 16, 52);
    let mut x = 0i32;
    while x < 480 {
        let w = 18 + rng.below(30) as i32;
        let h = 24 + rng.below(70) as i32;
        c.rect(x, 240 - h, w, h, dark);
        for wy in (244 - h)..238 {
            for wx in (x + 3)..(x + w - 3) {
                if rng.chance(18) {
                    c.set(wx, wy, Color32::from_rgb(255, 204, 92));
                }
            }
        }
        x += w + 2 + rng.below(6) as i32;
    }
    // ground + perspective grid
    c.rect(0, 240, 480, 80, Color32::from_rgb(16, 8, 34));
    let grid = Color32::from_rgb(214, 64, 158);
    for i in 0..5 {
        let y = 244 + i * i * 2 + i * 3;
        c.rect(0, y, 480, 1, grid);
    }
    for i in -6i32..=6 {
        c.line(240 + i * 8, 240, 240 + i * 64, 320, 1, grid);
    }
    // boulevard dashes racing toward the horizon
    for i in 0..6 {
        let w = 4 + i * 3;
        c.rect(240 - w / 2, 248 + i * 12, w, 6, Color32::from_rgb(255, 214, 120));
    }
    let cap = "SUNSET BOULEVARD";
    c.text(
        (480 - Canvas::text_width(cap, 2)) / 2,
        298,
        2,
        Color32::from_rgb(255, 214, 120),
        cap,
    );
    c
}

/// Asset 5: a theatre marquee board, bulbs and all.
fn midnight_marquee() -> Canvas {
    let mut rng = Rng(0x5eed_0005);
    let mut c = Canvas::new(480, 320, Color32::from_rgb(9, 9, 20));
    // stars
    for _ in 0..220 {
        let x = rng.below(480) as i32;
        let y = rng.below(320) as i32;
        c.set(x, y, Color32::from_rgb(180, 200, 240));
    }
    let cap = "TONIGHT ONLY";
    c.text(
        (480 - Canvas::text_width(cap, 2)) / 2,
        18,
        2,
        Color32::from_rgb(255, 214, 120),
        cap,
    );
    // board + inner screen
    c.rect(56, 52, 368, 216, Color32::from_rgb(26, 14, 30));
    c.rect_outline(56, 52, 368, 216, 4, Color32::from_rgb(120, 24, 48));
    c.rect(84, 88, 312, 128, Color32::from_rgb(14, 10, 24));
    // chase bulbs around the board
    let bulb_on = Color32::from_rgb(255, 214, 120);
    let bulb_off = Color32::from_rgb(122, 84, 44);
    let mut bx = 66i32;
    while bx < 414 {
        c.circle(bx, 62, 4, if rng.chance(72) { bulb_on } else { bulb_off });
        c.circle(bx, 258, 4, if rng.chance(72) { bulb_on } else { bulb_off });
        bx += 17;
    }
    let mut by = 79i32;
    while by < 251 {
        c.circle(66, by, 4, if rng.chance(72) { bulb_on } else { bulb_off });
        c.circle(414, by, 4, if rng.chance(72) { bulb_on } else { bulb_off });
        by += 17;
    }
    // board text
    let top = "NOW SHOWING";
    c.text(
        (480 - Canvas::text_width(top, 3)) / 2,
        100,
        3,
        Color32::from_rgb(255, 214, 120),
        top,
    );
    let big = "LIVE";
    c.text(
        (480 - Canvas::text_width(big, 7)) / 2,
        132,
        7,
        Color32::from_rgb(255, 90, 90),
        big,
    );
    let sub = "NO RERUNS";
    c.text(
        (480 - Canvas::text_width(sub, 2)) / 2,
        190,
        2,
        Color32::from_rgb(120, 230, 255),
        sub,
    );
    // legs + ground
    c.rect(120, 268, 16, 40, Color32::from_rgb(40, 30, 48));
    c.rect(344, 268, 16, 40, Color32::from_rgb(40, 30, 48));
    c.rect(80, 304, 320, 8, Color32::from_rgb(28, 22, 36));
    c
}

pub fn builtin_asset(index: usize) -> BuiltinAsset {
    match index % 6 {
        0 => BuiltinAsset {
            name: "tv_static_eye.png",
            image: static_eye().into_image(),
        },
        1 => BuiltinAsset {
            name: "pressed_record.png",
            image: pressed_record().into_image(),
        },
        2 => BuiltinAsset {
            name: "launch_vs_couch.png",
            image: launch_vs_couch().into_image(),
        },
        3 => BuiltinAsset {
            name: "daily_signal.png",
            image: broadsheet().into_image(),
        },
        4 => BuiltinAsset {
            name: "sunset_boulevard.png",
            image: sunset_boulevard().into_image(),
        },
        _ => BuiltinAsset {
            name: "midnight_marquee.png",
            image: midnight_marquee().into_image(),
        },
    }
}

pub const BUILTIN_NAMES: [&str; 6] = [
    "tv_static_eye.png",
    "pressed_record.png",
    "launch_vs_couch.png",
    "daily_signal.png",
    "sunset_boulevard.png",
    "midnight_marquee.png",
];

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            b'=' => Some(0),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let n = (val(chunk[0])? << 18) | (val(chunk[1])? << 12) | (val(chunk[2])? << 6) | val(chunk[3])?;
        out.push((n >> 16) as u8);
        if chunk[2] != b'=' {
            out.push((n >> 8) as u8);
        }
        if chunk[3] != b'=' {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// Decode a dropped PNG/JPEG/etc. into an egui image (capped at 1024px).
pub fn decode_image(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.thumbnail(1024, 1024);
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let pixels: Vec<Color32> = rgba
        .pixels()
        .map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    Some(ColorImage {
        size: [w, h],
        pixels,
    })
}
