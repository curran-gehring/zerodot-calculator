//! Thin drawing layer over Direct2D and DirectWrite. All coordinates are logical pixels;
//! the render target's DPI maps them to the screen.

use std::collections::HashMap;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{PCWSTR, Result, w};
use windows_numerics::Vector2;
use zerodot::MathLine;

use super::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Title,
    Tape,
    TapeBold,
    Count,
    Angle,
    FnKey,
    Digit,
    Op,
    Hint,
    /// The big answer, at a size in whole pixels.
    Result(u32),
    /// Math on the expression line and tape: size in tenths of a pixel, semibold or not.
    Math(u32, bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    round: ID2D1StrokeStyle,
    fonts: HashMap<Font, IDWriteTextFormat>,
    dpi: f32,
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let c = |s: u32| ((rgb >> s) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: c(16),
        g: c(8),
        b: c(0),
        a: 1.0,
    }
}

fn rf(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            Ok(Gfx {
                d2d,
                dw,
                rt: None,
                brush: None,
                round,
                fonts: HashMap::new(),
                dpi: 96.0,
            })
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        if let Some(rt) = &self.rt {
            unsafe { rt.SetDpi(dpi, dpi) };
        }
    }

    pub fn resize(&mut self, hwnd: HWND) {
        if let Some(rt) = &self.rt {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: (rc.right - rc.left) as u32,
                    height: (rc.bottom - rc.top) as u32,
                });
            }
        }
    }

    /// Starts a frame, creating the render target on first use or after a device loss.
    pub fn begin(&mut self, hwnd: HWND, clear: u32) -> Result<()> {
        unsafe {
            if self.rt.is_none() {
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc)?;
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: self.dpi,
                    dpiY: self.dpi,
                    ..Default::default()
                };
                let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: (rc.right - rc.left) as u32,
                        height: (rc.bottom - rc.top) as u32,
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                let rt = self.d2d.CreateHwndRenderTarget(&props, &hprops)?;
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                self.brush = Some(rt.CreateSolidColorBrush(&color(0), None)?);
                self.rt = Some(rt);
            }
            let rt = self.rt.as_ref().unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&color(clear)));
        }
        Ok(())
    }

    /// Ends a frame. A lost device drops the target so the next frame recreates it;
    /// `has_target` then reports false so the caller can ask for that next frame.
    pub fn end(&mut self) -> Result<()> {
        let r = unsafe { self.rt().EndDraw(None, None) };
        match r {
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.rt = None;
                self.brush = None;
                Ok(())
            }
            other => other,
        }
    }

    pub fn has_target(&self) -> bool {
        self.rt.is_some()
    }

    fn rt(&self) -> &ID2D1HwndRenderTarget {
        self.rt
            .as_ref()
            .expect("render target exists between begin and end")
    }

    fn brush(&self, rgb: u32) -> &ID2D1SolidColorBrush {
        let b = self
            .brush
            .as_ref()
            .expect("brush exists between begin and end");
        unsafe { b.SetColor(&color(rgb)) };
        b
    }

    pub fn fill(&self, r: Rect, radius: f32, rgb: u32) {
        unsafe {
            let rr = D2D1_ROUNDED_RECT {
                rect: rf(r),
                radiusX: radius,
                radiusY: radius,
            };
            self.rt().FillRoundedRectangle(&rr, self.brush(rgb));
        }
    }

    /// A 1px outline drawn inside `r`.
    pub fn outline(&self, r: Rect, radius: f32, rgb: u32) {
        unsafe {
            let inner = Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0);
            let rr = D2D1_ROUNDED_RECT {
                rect: rf(inner),
                radiusX: radius,
                radiusY: radius,
            };
            self.rt()
                .DrawRoundedRectangle(&rr, self.brush(rgb), 1.0, None);
        }
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, rgb: u32) {
        unsafe {
            self.rt().DrawLine(
                Vector2 { x: x0, y: y0 },
                Vector2 { x: x1, y: y1 },
                self.brush(rgb),
                width,
                &self.round,
            );
        }
    }

    /// An icon drawn from a polyline in a 24-unit box, placed at `(x, y)` scaled to `size`.
    pub fn icon(
        &self,
        points: &[(f32, f32)],
        closed: bool,
        x: f32,
        y: f32,
        size: f32,
        width: f32,
        rgb: u32,
    ) -> Result<()> {
        let k = size / 24.0;
        let abs: Vec<(f32, f32)> = points
            .iter()
            .map(|&(px, py)| (x + px * k, y + py * k))
            .collect();
        self.polyline(&abs, closed, width, rgb)
    }

    /// Lines joining `points` (logical pixels), with round joins and ends.
    pub fn polyline(
        &self,
        points: &[(f32, f32)],
        closed: bool,
        width: f32,
        rgb: u32,
    ) -> Result<()> {
        let p = |(x, y): (f32, f32)| Vector2 { x, y };
        unsafe {
            let geo = self.d2d.CreatePathGeometry()?;
            let sink = geo.Open()?;
            sink.BeginFigure(p(points[0]), D2D1_FIGURE_BEGIN_HOLLOW);
            for &pt in &points[1..] {
                sink.AddLine(p(pt));
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close()?;
            self.rt()
                .DrawGeometry(&geo, self.brush(rgb), width, &self.round);
        }
        Ok(())
    }

    pub fn clip(&self, r: Rect) {
        unsafe {
            self.rt()
                .PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_ALIASED)
        };
    }

    pub fn unclip(&self) {
        unsafe { self.rt().PopAxisAlignedClip() };
    }

    fn format(&mut self, f: Font) -> Result<IDWriteTextFormat> {
        if let Some(x) = self.fonts.get(&f) {
            return Ok(x.clone());
        }
        const BAHN: PCWSTR = w!("Bahnschrift");
        const SEGOE: PCWSTR = w!("Segoe UI Variable Text");
        let (family, weight, size) = match f {
            Font::Title => (SEGOE, DWRITE_FONT_WEIGHT_NORMAL, 12.0),
            Font::Hint => (SEGOE, DWRITE_FONT_WEIGHT_NORMAL, 11.0),
            Font::Tape => (BAHN, DWRITE_FONT_WEIGHT_NORMAL, 15.0),
            Font::TapeBold => (BAHN, DWRITE_FONT_WEIGHT_SEMI_BOLD, 15.0),
            Font::Count => (BAHN, DWRITE_FONT_WEIGHT_NORMAL, 12.0),
            Font::Angle => (BAHN, DWRITE_FONT_WEIGHT_SEMI_BOLD, 10.5),
            Font::FnKey => (BAHN, DWRITE_FONT_WEIGHT_NORMAL, 17.0),
            Font::Digit => (BAHN, DWRITE_FONT_WEIGHT_NORMAL, 26.0),
            Font::Op => (BAHN, DWRITE_FONT_WEIGHT_NORMAL, 30.0),
            Font::Result(px) => (BAHN, DWRITE_FONT_WEIGHT_SEMI_BOLD, px as f32),
            Font::Math(tenths, bold) => (
                BAHN,
                if bold {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                tenths as f32 / 10.0,
            ),
        };
        let fmt = unsafe {
            let fmt = self.dw.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt
        };
        self.fonts.insert(f, fmt.clone());
        Ok(fmt)
    }

    fn layout(&mut self, s: &str, f: Font, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let fmt = self.format(f)?;
        unsafe {
            self.dw
                .CreateTextLayout(&wide(s), &fmt, w.max(1.0), h.max(1.0))
        }
    }

    /// Width of `s` in font `f`.
    pub fn measure(&mut self, s: &str, f: Font) -> Result<f32> {
        let l = self.layout(s, f, 10_000.0, 100.0)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { l.GetMetrics(&mut m)? };
        Ok(m.widthIncludingTrailingWhitespace)
    }

    /// Draws `s` in `r`, aligned horizontally as asked and centred vertically.
    pub fn text(&mut self, s: &str, f: Font, r: Rect, align: Align, rgb: u32) -> Result<()> {
        let l = self.layout(s, f, r.w, r.h)?;
        unsafe {
            l.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            self.rt().DrawTextLayout(
                Vector2 { x: r.x, y: r.y },
                &l,
                self.brush(rgb),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// Where text in `base`-px math sits in `r`: the baseline of a vertically centred line.
    pub fn baseline_in(&mut self, r: Rect, base: f32, bold: bool) -> Result<f32> {
        let l = self.layout(
            "0",
            Font::Math((base * 10.0).round() as u32, bold),
            1000.0,
            200.0,
        )?;
        let (height, baseline) = line_metrics(&l)?;
        Ok(r.y + (r.h - height) / 2.0 + baseline)
    }

    /// Measures a math line: where each char starts, how runs and roots will be drawn.
    pub fn math_layout(&mut self, m: &MathLine, base: f32, bold: bool) -> Result<MathLayout> {
        let chars = m.chars();
        let lv = m.levels();
        let is_sign = |i: usize| m.roots().iter().any(|r| r.sign == i);
        let mut xs = vec![0.0f32; chars.len() + 1];
        let mut runs = Vec::new();
        let mut x = 0.0f32;
        let mut i = 0;
        while i < chars.len() {
            let level = lv[i];
            let size = math_size(base, level);
            if is_sign(i) {
                xs[i] = x;
                x += size * SIGN_W;
                i += 1;
                continue;
            }
            let mut j = i;
            while j < chars.len() && lv[j] == level && !is_sign(j) {
                j += 1;
            }
            let text: String = chars[i..j].iter().collect();
            let layout = self.layout(
                &text,
                Font::Math((size * 10.0).round() as u32, bold),
                10_000.0,
                200.0,
            )?;
            let mut units = 0u32;
            for k in i..j {
                xs[k] = x + hit_x(&layout, units)?;
                units += chars[k].len_utf16() as u32;
            }
            let mut tm = DWRITE_TEXT_METRICS::default();
            unsafe { layout.GetMetrics(&mut tm)? };
            let (_, baseline) = line_metrics(&layout)?;
            runs.push(MathRun {
                layout,
                x,
                level,
                baseline,
            });
            x += tm.widthIncludingTrailingWhitespace;
            i = j;
        }
        xs[chars.len()] = x;

        // Each bar clears what is under it, and an outer root's bar clears inner ones.
        let mut roots: Vec<RootGeo> = Vec::new();
        for (r, h) in root_bars(m, base) {
            let level = lv[r.sign];
            let empty = r.end <= r.sign + 1;
            let mut end_x = if empty {
                xs[r.sign] + math_size(base, level) * SIGN_W + 4.0
            } else {
                xs[r.end]
            };
            // an empty inner root draws a short stub past its sign; cover it too
            for inner in &roots {
                if inner.sign > r.sign && inner.end <= r.end {
                    end_x = end_x.max(inner.end_x);
                }
            }
            roots.push(RootGeo {
                sign: r.sign,
                end: r.end,
                x: xs[r.sign],
                end_x,
                level,
                bar: h,
            });
        }
        Ok(MathLayout {
            xs,
            width: x,
            runs,
            roots,
            base,
        })
    }

    /// Draws a measured math line starting at `x0` on `baseline`.
    pub fn draw_math(&self, lay: &MathLayout, x0: f32, baseline: f32, rgb: u32) -> Result<()> {
        for run in &lay.runs {
            let top = baseline - math_raise(lay.base, run.level) - run.baseline;
            unsafe {
                self.rt().DrawTextLayout(
                    Vector2 {
                        x: x0 + run.x,
                        y: top,
                    },
                    &run.layout,
                    self.brush(rgb),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
        for r in &lay.roots {
            let s = math_size(lay.base, r.level);
            let b = baseline - math_raise(lay.base, r.level);
            let w = s * SIGN_W;
            let sx = x0 + r.x;
            let bar = baseline - r.bar;
            // tick, down to the line, up to the bar, then along it: one stroke
            let points = [
                (sx + 0.06 * w, b - 0.40 * s),
                (sx + 0.26 * w, b - 0.47 * s),
                (sx + 0.52 * w, b + 0.02 * s),
                (sx + 0.92 * w, bar),
                (x0 + r.end_x + 0.5, bar),
            ];
            self.polyline(&points, false, (1.25 * s / 15.0).max(0.9), rgb)?;
        }
        Ok(())
    }
}

/// The sign's width and a digit's height, as fractions of the font size.
const SIGN_W: f32 = 0.78;
const CAP: f32 = 0.72;

/// Deeper powers than this are drawn like this level, so a line never outgrows its room.
const MAX_LEVEL: u8 = 3;
/// The highest a root's bar goes above the baseline, as a multiple of the font size.
const MAX_BAR: f32 = 1.75;

/// Font size at `level`: each power is 70% of the level below.
pub fn math_size(base: f32, level: u8) -> f32 {
    (base * 0.7f32.powi(level.min(MAX_LEVEL) as i32)).max(7.0)
}

/// How far the baseline of `level` sits above the line's.
pub fn math_raise(base: f32, level: u8) -> f32 {
    (0..level.min(MAX_LEVEL))
        .map(|k| base * 0.7f32.powi(k as i32) * 0.42)
        .sum()
}

struct MathRun {
    layout: IDWriteTextLayout,
    x: f32,
    level: u8,
    /// The run's own baseline from its top.
    baseline: f32,
}

struct RootGeo {
    sign: usize,
    end: usize,
    x: f32,
    end_x: f32,
    level: u8,
    /// Height of the bar above the line's baseline.
    bar: f32,
}

/// A math line measured by `Gfx::math_layout`.
pub struct MathLayout {
    /// Left edge of each char, relative to the line's start; the last entry is the end.
    pub xs: Vec<f32>,
    pub width: f32,
    runs: Vec<MathRun>,
    roots: Vec<RootGeo>,
    base: f32,
}

impl MathLayout {
    /// The caret before char `index`, at `level`, for a line drawn at `x0` on `baseline`.
    pub fn caret(&self, index: usize, level: u8, x0: f32, baseline: f32) -> Rect {
        let s = math_size(self.base, level);
        let top = baseline - math_raise(self.base, level) - s * 0.92;
        Rect::new(
            x0 + self.xs[index.min(self.xs.len() - 1)],
            top,
            1.5,
            s * 1.18,
        )
    }
}

fn hit_x(l: &IDWriteTextLayout, units: u32) -> Result<f32> {
    if units == 0 {
        return Ok(0.0);
    }
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut hit = DWRITE_HIT_TEST_METRICS::default();
    unsafe { l.HitTestTextPosition(units, false, &mut x, &mut y, &mut hit)? };
    Ok(x)
}

/// (line height, baseline from the top) of a one-line layout.
fn line_metrics(l: &IDWriteTextLayout) -> Result<(f32, f32)> {
    let mut lines = [DWRITE_LINE_METRICS::default(); 1];
    let mut count = 0u32;
    unsafe { l.GetLineMetrics(Some(&mut lines), &mut count)? };
    Ok((lines[0].height, lines[0].baseline))
}

/// Each root with the height of its bar above the line's baseline, smallest roots first.
/// A bar clears what is under it, and an outer bar clears inner ones, up to a ceiling.
fn root_bars(m: &MathLine, base: f32) -> Vec<(zerodot::Root, f32)> {
    let lv = m.levels();
    let is_sign = |i: usize| m.roots().iter().any(|r| r.sign == i);
    let top = |k: usize| math_raise(base, lv[k]) + math_size(base, lv[k]) * CAP;
    let mut by_size: Vec<_> = m.roots().to_vec();
    by_size.sort_by_key(|r| r.end - r.sign);
    let mut out: Vec<(zerodot::Root, f32)> = Vec::new();
    for r in by_size {
        let level = lv[r.sign];
        let mut h = top(r.sign);
        for k in r.sign + 1..r.end {
            if !is_sign(k) {
                h = h.max(top(k));
            }
        }
        for (inner, ih) in &out {
            if inner.sign > r.sign && inner.end <= r.end {
                h = h.max(*ih);
            }
        }
        h += 2.4 * (math_size(base, level) / base).max(0.7);
        out.push((r, h.min(base * MAX_BAR)));
    }
    out
}

/// How far a math line reaches above its baseline, root bars included.
pub fn math_ascent(m: &MathLine, base: f32) -> f32 {
    let lv = m.levels();
    let text = (0..m.len())
        .map(|k| math_raise(base, lv[k]) + math_size(base, lv[k]) * CAP)
        .fold(0.0f32, f32::max);
    let bars = root_bars(m, base)
        .into_iter()
        .map(|(_, h)| h + 1.0)
        .fold(0.0f32, f32::max);
    text.max(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested_roots(depth: usize) -> MathLine {
        let mut m = MathLine::new();
        let mut open = Vec::new();
        for _ in 0..depth {
            open.push(m.open_root(0));
        }
        m.push("2", 0);
        for r in open.into_iter().rev() {
            m.close_root(r);
        }
        m
    }

    #[test]
    fn deep_nesting_stays_within_its_room() {
        let deep = nested_roots(20);
        assert!(math_ascent(&deep, 15.0) <= 15.0 * MAX_BAR + 1.0);
        let mut powers = MathLine::plain("2");
        for level in 1..=40 {
            powers.push("2", level);
        }
        assert!(math_ascent(&powers, 15.0) <= math_ascent(&nested_roots(0), 15.0) + 15.0);
        // ordinary lines are no taller than before
        assert!(math_ascent(&MathLine::plain("1,234 + 5"), 15.0) < 14.0);
    }
}
