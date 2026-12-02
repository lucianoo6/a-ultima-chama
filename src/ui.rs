//! Screen-space UI: a procedural 5x7 pixel font (with Portuguese accents and a few
//! icons) baked into a tiny atlas, plus an immediate-mode quad batch that the
//! renderer draws on top of the final image.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

pub const ATLAS_W: usize = 128;
pub const ATLAS_H: usize = 128;
const CELL_W: usize = 8;
const CELL_H: usize = 12;
/// Rows reserved above a glyph for accents.
const TOP: usize = 3;
pub const LINE_H: f32 = 12.0;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

pub type Color = [f32; 4];
pub const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
pub const GOLD: Color = [1.0, 0.82, 0.38, 1.0];
pub const DIM: Color = [0.72, 0.70, 0.78, 1.0];
pub const SHADOW: Color = [0.05, 0.03, 0.08, 0.85];

pub fn with_alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

#[rustfmt::skip]
const GLYPHS: &[(char, [&str; 7])] = &[
    ('A', [" ### ","#   #","#   #","#####","#   #","#   #","#   #"]),
    ('B', ["#### ","#   #","#   #","#### ","#   #","#   #","#### "]),
    ('C', [" ### ","#   #","#    ","#    ","#    ","#   #"," ### "]),
    ('D', ["#### ","#   #","#   #","#   #","#   #","#   #","#### "]),
    ('E', ["#####","#    ","#    ","#### ","#    ","#    ","#####"]),
    ('F', ["#####","#    ","#    ","#### ","#    ","#    ","#    "]),
    ('G', [" ### ","#   #","#    ","# ###","#   #","#   #"," ####"]),
    ('H', ["#   #","#   #","#   #","#####","#   #","#   #","#   #"]),
    ('I', ["###"," # "," # "," # "," # "," # ","###"]),
    ('J', ["  ###","   # ","   # ","   # ","   # ","#  # "," ##  "]),
    ('K', ["#   #","#  # ","# #  ","##   ","# #  ","#  # ","#   #"]),
    ('L', ["#    ","#    ","#    ","#    ","#    ","#    ","#####"]),
    ('M', ["#   #","## ##","# # #","# # #","#   #","#   #","#   #"]),
    ('N', ["#   #","##  #","# # #","#  ##","#   #","#   #","#   #"]),
    ('O', [" ### ","#   #","#   #","#   #","#   #","#   #"," ### "]),
    ('P', ["#### ","#   #","#   #","#### ","#    ","#    ","#    "]),
    ('Q', [" ### ","#   #","#   #","#   #","# # #","#  # "," ## #"]),
    ('R', ["#### ","#   #","#   #","#### ","# #  ","#  # ","#   #"]),
    ('S', [" ####","#    ","#    "," ### ","    #","    #","#### "]),
    ('T', ["#####","  #  ","  #  ","  #  ","  #  ","  #  ","  #  "]),
    ('U', ["#   #","#   #","#   #","#   #","#   #","#   #"," ### "]),
    ('V', ["#   #","#   #","#   #","#   #","#   #"," # # ","  #  "]),
    ('W', ["#   #","#   #","#   #","# # #","# # #","# # #"," # # "]),
    ('X', ["#   #","#   #"," # # ","  #  "," # # ","#   #","#   #"]),
    ('Y', ["#   #","#   #"," # # ","  #  ","  #  ","  #  ","  #  "]),
    ('Z', ["#####","    #","   # ","  #  "," #   ","#    ","#####"]),
    ('0', [" ### ","#   #","#  ##","# # #","##  #","#   #"," ### "]),
    ('1', [" # ","## "," # "," # "," # "," # ","###"]),
    ('2', [" ### ","#   #","    #","   # ","  #  "," #   ","#####"]),
    ('3', ["#####","   # ","  #  ","   # ","    #","#   #"," ### "]),
    ('4', ["   # ","  ## "," # # ","#  # ","#####","   # ","   # "]),
    ('5', ["#####","#    ","#### ","    #","    #","#   #"," ### "]),
    ('6', ["  ## "," #   ","#    ","#### ","#   #","#   #"," ### "]),
    ('7', ["#####","    #","   # ","  #  "," #   "," #   "," #   "]),
    ('8', [" ### ","#   #","#   #"," ### ","#   #","#   #"," ### "]),
    ('9', [" ### ","#   #","#   #"," ####","    #","   # "," ##  "]),
    ('.', ["  ","  ","  ","  ","  ","##","##"]),
    (',', ["  ","  ","  ","  ","##"," #","# "]),
    ('!', ["#","#","#","#","#"," ","#"]),
    ('?', [" ### ","#   #","    #","   # ","  #  ","     ","  #  "]),
    (':', ["  ","##","##","  ","##","##","  "]),
    (';', ["  ","##","##","  ","##"," #","# "]),
    ('\'', ["#","#","#"," "," "," "," "]),
    ('"', ["# #","# #","   ","   ","   ","   ","   "]),
    ('-', ["    ","    ","    ","####","    ","    ","    "]),
    ('+', ["     ","  #  ","  #  ","#####","  #  ","  #  ","     "]),
    ('/', ["    #","    #","   # ","  #  "," #   ","#    ","#    "]),
    ('(', ["  #"," # ","#  ","#  ","#  "," # ","  #"]),
    (')', ["#  "," # ","  #","  #","  #"," # ","#  "]),
    ('[', ["###","#  ","#  ","#  ","#  ","#  ","###"]),
    (']', ["###","  #","  #","  #","  #","  #","###"]),
    ('%', ["##  #","## # ","   # ","  #  "," #   "," # ##","#  ##"]),
    ('<', ["   #","  # "," #  ","#   "," #  ","  # ","   #"]),
    ('>', ["#   "," #  ","  # ","   #","  # "," #  ","#   "]),
    ('=', ["    ","    ","####","    ","####","    ","    "]),
    ('*', ["     ","# # #"," ### ","#####"," ### ","# # #","     "]),
    ('·', ["  ","  ","  ","##","##","  ","  "]),
    ('_', ["     ","     ","     ","     ","     ","     ","#####"]),
    // icons
    ('♥', [" ## ## ","#######","#######","#######"," ##### ","  ###  ","   #   "]),
    ('♡', [" ## ## ","#  #  #","#     #","#     #"," #   # ","  # #  ","   #   "]),
    ('✦', ["  #  ","  #  "," ### "," ## #","#####","#####"," ### "]),
    ('●', ["  ## "," ##  ","  #  "," ### ","#####","#####"," ### "]),
    ('★', ["   #   ","   #   ","#######"," ##### ","  ###  "," ## ## ","#     #"]),
    ('▶', ["#   ","##  ","### ","####","### ","##  ","#   "]),
    ('◆', ["   #   ","  ###  "," ##### ","#######"," ##### ","  ###  ","   #   "]),
    ('■', ["######","######","######","######","######","######","      "]),
];

#[rustfmt::skip]
const ACCENTS: &[(&str, [&str; 2])] = &[
    ("acute", ["   # ", "  #  "]),
    ("grave", [" #   ", "  #  "]),
    ("circ",  ["  #  ", " # # "]),
    ("tilde", [" ## #", "#  # "]),
    ("diaer", [" # # ", "     "]),
];

fn decompose(c: char) -> (char, Option<&'static str>, bool) {
    match c {
        'Á' => ('A', Some("acute"), false),
        'À' => ('A', Some("grave"), false),
        'Â' => ('A', Some("circ"), false),
        'Ã' => ('A', Some("tilde"), false),
        'É' => ('E', Some("acute"), false),
        'Ê' => ('E', Some("circ"), false),
        'Í' => ('I', Some("acute"), false),
        'Ó' => ('O', Some("acute"), false),
        'Ô' => ('O', Some("circ"), false),
        'Õ' => ('O', Some("tilde"), false),
        'Ú' => ('U', Some("acute"), false),
        'Ü' => ('U', Some("diaer"), false),
        'Ç' => ('C', None, true),
        _ => (c, None, false),
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    x: usize,
    y: usize,
    w: usize,
}

pub struct Font {
    glyphs: HashMap<char, Glyph>,
    pub rgba: Vec<u8>,
    white_uv: [f32; 2],
}

impl Font {
    pub fn new() -> Self {
        let mut rgba = vec![0u8; ATLAS_W * ATLAS_H * 4];
        let mut glyphs = HashMap::new();
        let cols = ATLAS_W / CELL_W;
        let put = |rgba: &mut Vec<u8>, x: usize, y: usize| {
            let i = (y * ATLAS_W + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        };
        let mut slot = 0usize;
        let mut bake = |ch: char, rows: &[&str; 7], accent: Option<&[&str; 2]>, cedilla: bool, rgba: &mut Vec<u8>, glyphs: &mut HashMap<char, Glyph>| {
            let (cx, cy) = ((slot % cols) * CELL_W, (slot / cols) * CELL_H);
            slot += 1;
            let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(1);
            for (j, row) in rows.iter().enumerate() {
                for (i, c) in row.chars().enumerate() {
                    if c == '#' {
                        put(rgba, cx + i, cy + TOP + j);
                    }
                }
            }
            if let Some(acc) = accent {
                let off = (w as i32 - 5) / 2;
                for (j, row) in acc.iter().enumerate() {
                    for (i, c) in row.chars().enumerate() {
                        let x = i as i32 + off;
                        if c == '#' && x >= 0 && (x as usize) < CELL_W {
                            put(rgba, cx + x as usize, cy + j);
                        }
                    }
                }
            }
            if cedilla {
                put(rgba, cx + 2, cy + TOP + 7);
                put(rgba, cx + 1, cy + TOP + 8);
            }
            glyphs.insert(ch, Glyph { x: cx, y: cy, w });
        };
        for (ch, rows) in GLYPHS {
            bake(*ch, rows, None, false, &mut rgba, &mut glyphs);
        }
        for ch in ['Á', 'À', 'Â', 'Ã', 'É', 'Ê', 'Í', 'Ó', 'Ô', 'Õ', 'Ú', 'Ü', 'Ç'] {
            let (base, acc, ced) = decompose(ch);
            let rows = GLYPHS.iter().find(|g| g.0 == base).unwrap().1;
            let acc = acc.map(|a| &ACCENTS.iter().find(|x| x.0 == a).unwrap().1);
            bake(ch, &rows, acc, ced, &mut rgba, &mut glyphs);
        }
        // a solid 2x2 white block in the last cell for flat rectangles
        let (wx, wy) = (ATLAS_W - 4, ATLAS_H - 4);
        for y in wy..wy + 2 {
            for x in wx..wx + 2 {
                put(&mut rgba, x, y);
            }
        }
        let white_uv = [(wx as f32 + 1.0) / ATLAS_W as f32, (wy as f32 + 1.0) / ATLAS_H as f32];
        Self { glyphs, rgba, white_uv }
    }

    fn glyph(&self, c: char) -> Option<Glyph> {
        let up = c.to_uppercase().next().unwrap_or(c);
        self.glyphs.get(&up).copied()
    }

    /// Advance width of a character in font pixels.
    fn advance(&self, c: char) -> f32 {
        if c == ' ' {
            return 4.0;
        }
        self.glyph(c).map_or(4.0, |g| g.w as f32 + 1.0)
    }

    pub fn measure(&self, s: &str) -> f32 {
        let w: f32 = s.chars().map(|c| self.advance(c)).sum();
        (w - 1.0).max(0.0)
    }
}

/// Immediate-mode UI batch, rebuilt every frame.
pub struct Ui {
    pub font: Font,
    pub verts: Vec<UiVertex>,
    pub w: f32,
    pub h: f32,
    /// Pixel scale for the font (1 font pixel = `scale` screen pixels).
    pub scale: f32,
}

impl Ui {
    pub fn new() -> Self {
        Self { font: Font::new(), verts: Vec::with_capacity(32768), w: 1280.0, h: 720.0, scale: 2.0 }
    }

    pub fn begin(&mut self, w: u32, h: u32) {
        self.verts.clear();
        self.w = w as f32;
        self.h = h as f32;
        self.scale = (self.h / 340.0).round().max(1.0);
    }

    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: Color) {
        let (x0, y0, x1, y1) = (x, y, x + w, y + h);
        let v = |px: f32, py: f32, u: f32, vv: f32| UiVertex { pos: [px, py], uv: [u, vv], color };
        let (a, b, c, d) = (v(x0, y0, uv[0], uv[1]), v(x1, y0, uv[2], uv[1]), v(x1, y1, uv[2], uv[3]), v(x0, y1, uv[0], uv[3]));
        self.verts.extend_from_slice(&[a, b, c, a, c, d]);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let u = self.font.white_uv;
        self.quad(x, y, w, h, [u[0], u[1], u[0], u[1]], color);
    }

    /// Flat-coloured arbitrary quad (corners in order).
    pub fn quad_pts(&mut self, p: [[f32; 2]; 4], color: Color) {
        let u = self.font.white_uv;
        let v = |q: [f32; 2]| UiVertex { pos: q, uv: u, color };
        let (a, b, c, d) = (v(p[0]), v(p[1]), v(p[2]), v(p[3]));
        self.verts.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Filled ring between radii r0..r1 (r0 = 0 gives a disc).
    pub fn ring(&mut self, cx: f32, cy: f32, r0: f32, r1: f32, color: Color) {
        let n = 48;
        for i in 0..n {
            let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
            let p = |a: f32, r: f32| [cx + a.cos() * r, cy + a.sin() * r];
            self.quad_pts([p(a0, r0), p(a0, r1), p(a1, r1), p(a1, r0)], color);
        }
    }

    /// Bordered translucent panel in the game's style.
    pub fn panel(&mut self, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
        let s = self.scale;
        self.rect(x + s, y + s, w, h, [0.0, 0.0, 0.0, 0.35 * alpha]);
        self.rect(x, y, w, h, [0.06, 0.05, 0.11, 0.86 * alpha]);
        let gold = [0.85, 0.68, 0.36, alpha];
        self.rect(x, y, w, s, gold);
        self.rect(x, y + h - s, w, s, gold);
        self.rect(x, y, s, h, gold);
        self.rect(x + w - s, y, s, h, gold);
        let inner = [0.38, 0.28, 0.20, alpha];
        self.rect(x + 2.0 * s, y + 2.0 * s, w - 4.0 * s, s, inner);
        // corner studs
        for (cx, cy) in [(x, y), (x + w - 3.0 * s, y), (x, y + h - 3.0 * s), (x + w - 3.0 * s, y + h - 3.0 * s)] {
            self.rect(cx, cy, 3.0 * s, 3.0 * s, [1.0, 0.88, 0.55, alpha]);
        }
    }

    pub fn measure(&self, s: &str, size: f32) -> f32 {
        self.font.measure(s) * self.scale * size
    }

    /// Draw text with its top-left at (x, y). `size` multiplies the UI scale.
    pub fn text(&mut self, x: f32, y: f32, s: &str, size: f32, color: Color) -> f32 {
        let px = self.scale * size;
        let mut cx = x;
        for c in s.chars() {
            if let Some(g) = self.font.glyph(c) {
                let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
                let uv = [g.x as f32 / aw, g.y as f32 / ah, (g.x + CELL_W) as f32 / aw, (g.y + CELL_H) as f32 / ah];
                self.quad(cx.round(), y.round(), CELL_W as f32 * px, CELL_H as f32 * px, uv, color);
            }
            cx += self.font.advance(c) * px;
        }
        cx - x
    }

    /// Text with a 1px drop shadow.
    pub fn text_sh(&mut self, x: f32, y: f32, s: &str, size: f32, color: Color) -> f32 {
        let o = self.scale * size.max(1.0).min(2.0);
        self.text(x + o, y + o, s, size, with_alpha(SHADOW, color[3]));
        self.text(x, y, s, size, color)
    }

    pub fn text_center(&mut self, cx: f32, y: f32, s: &str, size: f32, color: Color) {
        let w = self.measure(s, size);
        self.text_sh(cx - w * 0.5, y, s, size, color);
    }

    pub fn line_h(&self, size: f32) -> f32 {
        LINE_H * self.scale * size
    }

    /// Greedy word wrap to `max_w` screen pixels.
    pub fn wrap(&self, s: &str, size: f32, max_w: f32) -> Vec<String> {
        let mut out = Vec::new();
        for para in s.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.measure(&cand, size) > max_w && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    line = word.to_string();
                } else {
                    line = cand;
                }
            }
            out.push(line);
        }
        out
    }

    /// Project a world position to screen pixels (None if behind the camera).
    pub fn project(&self, vp: &Mat4, p: Vec3) -> Option<(f32, f32)> {
        let c = *vp * p.extend(1.0);
        if c.w <= 0.01 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(((n.x * 0.5 + 0.5) * self.w, (0.5 - n.y * 0.5) * self.h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn font_has_portuguese() {
        let f = Font::new();
        for c in "AÇÃOÉÍÓÚÂÊÔÕÀ0123456789.,!?:-♥✦★▶".chars() {
            assert!(f.glyph(c).is_some(), "missing {c}");
        }
        assert!(f.glyph('ç').is_some());
        assert!(f.measure("OLÁ") > 10.0);
    }
}
