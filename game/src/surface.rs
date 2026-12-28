//! The graphics of the HD version of pyprocgame, that used the renderer of SDL2: pictures, blits and text.
use ab_glyph::{Font as _, FontVec, GlyphId, PxScale, ScaleFont, point};
use pyo3::{exceptions::PyValueError, prelude::*, types::PyBytes};

type Color = [u8; 4];
type Rect = (f64, f64, f64, f64);

/// How a picture is drawn on another one. The numbers are those of SDL2.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Blend {
    None = 0,
    Over = 1,
    Add = 2,
    Mod = 4,
}

/// A picture, or "texture".
#[pyclass]
pub struct Surface {
    w: i64,
    h: i64,
    dots: Vec<Color>,
    mode: Blend,
    alpha: u8,
    color: [u8; 3],
}

fn mul(a: u8, b: u8) -> u32 {
    (u32::from(a) * u32::from(b) + 127) / 255
}

fn draw(src: Color, dst: &mut Color, mode: Blend) {
    let [r, g, b, a] = src;
    match mode {
        Blend::None => *dst = src,
        Blend::Over if a == 255 => *dst = src,
        Blend::Over if a == 0 => {}
        Blend::Over => {
            for (d, s) in dst.iter_mut().zip([r, g, b]) {
                *d = (mul(s, a) + mul(*d, 255 - a)).min(255) as u8;
            }
            dst[3] = (u32::from(a) + mul(dst[3], 255 - a)).min(255) as u8;
        }
        Blend::Add => {
            for (d, s) in dst.iter_mut().zip([r, g, b]) {
                *d = (mul(s, a) + u32::from(*d)).min(255) as u8;
            }
        }
        Blend::Mod => {
            for (d, s) in dst.iter_mut().zip([r, g, b]) {
                *d = mul(s, *d) as u8;
            }
        }
    }
}

#[pymethods]
impl Surface {
    #[new]
    #[pyo3(signature = (w, h, color = (0, 0, 0, 0)))]
    pub fn new(w: f64, h: f64, color: (u8, u8, u8, u8)) -> PyResult<Self> {
        let (w, h) = (w as i64, h as i64);
        if !(0..=16384).contains(&w) || !(0..=16384).contains(&h) {
            return Err(PyValueError::new_err(format!("A picture of {w} x {h} is not possible")));
        }
        Ok(Self { w, h, dots: vec![color.into(); (w * h) as usize], mode: Blend::Over, alpha: 255, color: [255; 3] })
    }
    /// From raw dots: `channels` is 3 or 4 (`alpha`: the fourth one counts), `key` is the color that is seen through.
    #[staticmethod]
    #[pyo3(signature = (w, h, bits, channels, alpha, key = None))]
    fn from_bits(w: i64, h: i64, bits: &[u8], channels: usize, alpha: bool, key: Option<(u8, u8, u8)>) -> PyResult<Self> {
        if w < 0 || h < 0 || !(3..=4).contains(&channels) || bits.len() < (w * h) as usize * channels {
            return Err(PyValueError::new_err("Not enough dots for this picture"));
        }
        let mut s = Self::new(w as f64, h as f64, (0, 0, 0, 0))?;
        for (d, b) in s.dots.iter_mut().zip(bits.chunks_exact(channels)) {
            let a = if alpha { b[3] } else { 255 };
            *d = [b[0], b[1], b[2], if key == Some((b[0], b[1], b[2])) { 0 } else { a }];
        }
        if !alpha && key.is_none() {
            s.mode = Blend::None;
        }
        Ok(s)
    }
    /// The framework goes from a "sprite" to its texture: they are the same thing here.
    #[getter]
    fn texture(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf
    }
    #[getter]
    fn size(&self) -> (i64, i64) {
        (self.w, self.h)
    }
    #[getter]
    fn _size(&self) -> (i64, i64) {
        (self.w, self.h)
    }
    /// "RGB" or "RGBA"
    fn bits<'py>(&self, py: Python<'py>, channels: usize) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.dots.iter().flat_map(|d| d[..channels.min(4)].iter().copied()).collect::<Vec<u8>>())
    }
    fn set_mode(&mut self, mode: i64) {
        self.mode = match mode {
            1 => Blend::Over,
            2 => Blend::Add,
            4 => Blend::Mod,
            _ => Blend::None,
        };
    }
    fn set_alpha(&mut self, alpha: f64) {
        self.alpha = alpha.clamp(0.0, 255.0) as u8;
    }
    fn set_color(&mut self, r: f64, g: f64, b: f64) {
        self.color = [r, g, b].map(|v| v.clamp(0.0, 255.0) as u8);
    }
    /// Replaces a rectangle by a color.
    #[pyo3(signature = (color, rect = None))]
    fn fill(&mut self, color: (u8, u8, u8, u8), rect: Option<Rect>) {
        let (x, y, w, h) = rect.map_or((0, 0, self.w, self.h), |r| (r.0 as i64, r.1 as i64, r.2 as i64, r.3 as i64));
        for yy in y.max(0)..(y + h).min(self.h) {
            let line = (yy * self.w) as usize;
            let (a, b) = (x.clamp(0, self.w) as usize, (x + w).clamp(0, self.w) as usize);
            if a < b {
                self.dots[line + a..line + b].fill(color.into());
            }
        }
    }
    /// Draws a part of a picture in a rectangle: scaled, turned by `angle` degrees around `origin`, flipped (1: left and
    /// right, 2: top and bottom).
    #[pyo3(signature = (src, area = None, to = None, angle = 0.0, origin = None, flip = 0))]
    fn blit(slf: &Bound<'_, Self>, src: &Bound<'_, Self>, area: Option<Rect>, to: Option<Rect>, angle: f64, origin: Option<(f64, f64)>, flip: i64) {
        let copy;
        let borrowed;
        let src: &Self = if slf.is(src) {
            let s = src.borrow();
            copy = Self { w: s.w, h: s.h, dots: s.dots.clone(), mode: s.mode, alpha: s.alpha, color: s.color };
            &copy
        } else {
            borrowed = src.borrow();
            &borrowed
        };
        let me = &mut *slf.borrow_mut();
        let (sx, sy, sw, sh) = area.map_or((0.0, 0.0, src.w as f64, src.h as f64), |r| (r.0.trunc(), r.1.trunc(), r.2.trunc(), r.3.trunc()));
        let (x, y, w, h) = to.map_or((0.0, 0.0, me.w as f64, me.h as f64), |r| (r.0.trunc(), r.1.trunc(), r.2.trunc(), r.3.trunc()));
        if sw <= 0.0 || sh <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let plain = src.alpha == 255 && src.color == [255; 3];
        let dot = |u: f64, v: f64| -> Option<Color> {
            // The part asked for may go over the edge: nothing there
            let (i, j) = ((sx + u * sw) as i64, (sy + v * sh) as i64);
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) || i < 0 || j < 0 || i >= src.w || j >= src.h {
                return None;
            }
            let d = src.dots[(j * src.w + i) as usize];
            Some(if plain { d } else { [mul(d[0], src.color[0]) as u8, mul(d[1], src.color[1]) as u8, mul(d[2], src.color[2]) as u8, mul(d[3], src.alpha) as u8] })
        };
        let (cx, cy) = origin.unwrap_or((w / 2.0, h / 2.0));
        let (sin, cos) = (-angle).to_radians().sin_cos();
        // The box that holds the turned rectangle
        let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|(px, py)| {
            let (dx, dy) = (px - cx, py - cy);
            (x + cx + dx * cos + dy * sin, y + cy - dx * sin + dy * cos)
        });
        let limit = |f: fn(f64, f64) -> f64, v: [f64; 4]| v.into_iter().reduce(f).unwrap_or(0.0);
        let (xs, ys) = (corners.map(|c| c.0), corners.map(|c| c.1));
        let (left, right) = (limit(f64::min, xs).floor().max(0.0) as i64, limit(f64::max, xs).ceil().min(me.w as f64) as i64);
        let (top, bottom) = (limit(f64::min, ys).floor().max(0.0) as i64, limit(f64::max, ys).ceil().min(me.h as f64) as i64);
        for j in top..bottom {
            for i in left..right {
                let (mut px, mut py) = (i as f64 + 0.5 - x, j as f64 + 0.5 - y);
                if angle != 0.0 {
                    let (dx, dy) = (px - cx, py - cy);
                    (px, py) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
                }
                let (mut u, mut v) = (px / w, py / h);
                if flip & 1 != 0 {
                    u = 1.0 - u;
                }
                if flip & 2 != 0 {
                    v = 1.0 - v;
                }
                if let Some(d) = dot(u, v) {
                    draw(d, &mut me.dots[(j * me.w + i) as usize], src.mode);
                }
            }
        }
    }
}

/// A TrueType or OpenType font.
#[pyclass]
pub struct Font {
    font: FontVec,
}

impl Font {
    fn scale(&self, size: f64) -> PxScale {
        // A size is the one of the "em", in dots
        let em = self.font.units_per_em().unwrap_or(1000.0);
        PxScale::from(size as f32 * self.font.height_unscaled() / em)
    }
    /// The letters with their positions, and the width of the text.
    fn layout(&self, text: &str, size: f64) -> (Vec<(GlyphId, f32)>, f32) {
        let font = self.font.as_scaled(self.scale(size));
        let (mut x, mut before, mut out) = (0.0, None, vec![]);
        for c in text.chars().filter(|c| !c.is_control()) {
            let g = font.glyph_id(c);
            if let Some(b) = before {
                x += font.kern(b, g);
            }
            out.push((g, x));
            x += font.h_advance(g);
            before = Some(g);
        }
        (out, x)
    }
}

#[pymethods]
impl Font {
    #[new]
    fn new(data: Vec<u8>) -> PyResult<Self> {
        // A collection holds several fonts: the first one
        FontVec::try_from_vec_and_index(data, 0).map(|font| Self { font }).map_err(|e| PyValueError::new_err(e.to_string()))
    }
    fn size(&self, text: &str, size: f64) -> (i64, i64) {
        let font = self.font.as_scaled(self.scale(size));
        (self.layout(text, size).1.ceil() as i64, font.height().ceil() as i64)
    }
    /// A picture of the text, `border` dots wider on each side.
    #[pyo3(signature = (text, size, color, back = None, border = 0))]
    fn render(&self, text: &str, size: f64, color: (u8, u8, u8, u8), back: Option<(u8, u8, u8, u8)>, border: i64) -> PyResult<Surface> {
        let border = border.clamp(0, 64);
        let (letters, _) = self.layout(text, size);
        let (w, h) = self.size(text, size);
        let (w, h) = (w.max(1) + 2 * border, h.max(1) + 2 * border);
        let mut cover = vec![0f32; (w * h) as usize];
        let scale = self.scale(size);
        let ascent = self.font.as_scaled(scale).ascent();
        for (id, x) in letters {
            let glyph = id.with_scale_and_position(scale, point(x + border as f32, ascent + border as f32));
            let Some(outline) = self.font.outline_glyph(glyph) else { continue };
            let b = outline.px_bounds();
            outline.draw(|i, j, c| {
                let (x, y) = (b.min.x as i64 + i64::from(i), b.min.y as i64 + i64::from(j));
                if x >= 0 && y >= 0 && x < w && y < h {
                    let d = &mut cover[(y * w + x) as usize];
                    *d = d.max(c);
                }
            });
        }
        if border > 0 {
            // The letters, thicker by the border
            let thin = std::mem::take(&mut cover);
            let around: Vec<(i64, i64)> = (-border..=border).flat_map(|y| (-border..=border).map(move |x| (x, y))).filter(|(x, y)| x * x + y * y <= border * border + border).collect();
            cover = vec![0f32; thin.len()];
            for (n, c) in thin.iter().enumerate().filter(|(_, c)| **c > 0.0) {
                let (x, y) = (n as i64 % w, n as i64 / w);
                for (dx, dy) in &around {
                    let (x, y) = (x + dx, y + dy);
                    if x >= 0 && y >= 0 && x < w && y < h {
                        let d = &mut cover[(y * w + x) as usize];
                        *d = d.max(*c);
                    }
                }
            }
        }
        let mut s = Surface::new(w as f64, h as f64, back.unwrap_or((color.0, color.1, color.2, 0)))?;
        for (d, c) in s.dots.iter_mut().zip(cover) {
            let a = (c.clamp(0.0, 1.0) * f32::from(color.3)).round() as u8;
            if back.is_some() {
                draw([color.0, color.1, color.2, a], d, Blend::Over);
            } else {
                d[3] = a;
            }
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blends() {
        let mix = |s, d: Color, m| {
            let mut d = d;
            draw(s, &mut d, m);
            d
        };
        assert_eq!(mix([255, 0, 0, 128], [0, 0, 255, 255], Blend::Over), [128, 0, 127, 255]);
        assert_eq!(mix([200, 0, 0, 255], [100, 10, 0, 255], Blend::Add), [255, 10, 0, 255]);
        assert_eq!(mix([255, 128, 0, 9], [100, 100, 100, 77], Blend::Mod), [100, 50, 0, 77]);
        assert_eq!(mix([1, 2, 3, 0], [9, 9, 9, 9], Blend::Over), [9, 9, 9, 9]);
    }
}
