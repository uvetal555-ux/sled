//! The words of a song: the line that is sung is bright, the others wait around it. The compositor moves them, and only
//! those that can be seen exist.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, scale, ui_color};
use crate::painter::{Align, Shared, TextStyle};
use crate::parts::glide;
use smooth_motion::Motion;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const SIZE: f32 = 20.0;
const WEIGHT: u16 = 700;
const GAP: f32 = 11.0;
/// The line in the middle of attention is this far from the top.
const ANCHOR: f32 = 38.0;
/// Where the lines fade out at the top and at the bottom.
const SOFT: (f32, f32) = (30.0, 46.0);
/// How large a line is while it is not sung.
const SMALL: f32 = 0.95;
/// What stands for music without words.
const REST: &str = "•  •  •";

/// All lines, broken to a width. Sizes are units of the interface.
pub struct Sheet {
    lines: Vec<(String, f32, f32)>,
    width: f32,
}
impl Sheet {
    pub fn new<'a>(sh: &Shared, lines: impl Iterator<Item = &'a str>, width: f32) -> Rc<Sheet> {
        let mut y = 0.0;
        let lines = lines.map(|t| {
            let t = if t.is_empty() { REST } else { t };
            let h = sh.measure(t, SIZE, WEIGHT, Some(width)).1.ceil();
            let top = y;
            y += h + GAP;
            (t.to_string(), top, h)
        });
        Rc::new(Sheet { lines: lines.collect(), width })
    }
    /// Where line `i` is, in a view with line `first` in the middle of attention.
    pub fn place(&self, i: usize, first: usize) -> Rect {
        let (_, top, h) = &self.lines[i];
        rect(0.0, ANCHOR + top - self.lines[first].1, self.width, *h)
    }
    /// The lines that can be seen then.
    pub fn seen(&self, first: usize, high: f32) -> Range<usize> {
        let place = |i: usize| self.place(i, first);
        let from = (0..first).rev().take_while(|i| place(*i).bottom() > 0.0).last().unwrap_or(first);
        let to = (first..self.lines.len()).take_while(|i| place(*i).y < high).last().unwrap_or(first);
        from..to + 1
    }
    pub fn text(&self, i: usize) -> &str {
        &self.lines[i].0
    }
    pub fn style(color: Color) -> TextStyle {
        TextStyle { size: SIZE, weight: WEIGHT, align: Align::Left, color, wrap: true }
    }
}

/// What is to be seen of a song.
#[derive(Clone)]
pub struct Verse {
    pub at: Rect,
    pub sheet: Rc<Sheet>,
    /// The line that is sung.
    pub on: Option<usize>,
    /// The line in the middle of attention: the same one, unless somebody reads elsewhere.
    pub first: usize,
    pub color: Color,
    /// Nobody knows when a line is sung, so none stands out.
    pub free: bool,
}
impl Verse {
    /// How bright a line is.
    pub fn light(&self, i: usize) -> f32 {
        if self.free {
            return 0.78;
        }
        if self.on == Some(i) {
            return 1.0;
        }
        // Somebody who looks for a place wants to read all of it.
        if self.on.is_some_and(|on| on != self.first) {
            return 0.55;
        }
        [0.42, 0.42, 0.32, 0.24][i.abs_diff(self.first).min(3)]
    }
}

struct Strip {
    layer: Layer,
    mask: CompositionLinearGradientBrush,
}
impl Drop for Strip {
    fn drop(&mut self) {
        // The mask looks at the visual that wears it, and neither would ever go.
        let _ = self.mask.StopAnimation(h!("Offset"));
        let _ = self.layer.visual.SetBrush(None::<&CompositionBrush>);
    }
}

pub struct Lyrics {
    pub visual: ContainerVisual,
    gfx: Rc<Gfx>,
    scale: f32,
    verse: Verse,
    strips: BTreeMap<usize, Strip>,
}
impl Lyrics {
    pub fn new(gfx: &Rc<Gfx>, scale: f32, v: &Verse) -> Result<Lyrics> {
        let visual = gfx.compositor.CreateContainerVisual()?;
        visual.SetOffset(Vector3 { X: (v.at.x * scale).round(), Y: (v.at.y * scale).round(), Z: 0.0 })?;
        visual.SetSize(Vector2 { X: v.at.w * scale, Y: v.at.h * scale })?;
        let mut l = Lyrics { visual, gfx: gfx.clone(), scale, verse: v.clone(), strips: BTreeMap::new() };
        for i in v.sheet.seen(v.first, v.at.h) {
            l.add(i, v.first, 0.0)?;
        }
        l.arrange(None)?;
        Ok(l)
    }
    /// Whether this can go on to show that. Otherwise it takes a new one.
    pub fn suits(&self, v: &Verse, scale: f32) -> bool {
        self.verse.at == v.at && self.verse.color == v.color && self.scale == scale && Rc::ptr_eq(&self.verse.sheet, &v.sheet) && !self.strips.values().any(|s| s.layer.stale())
    }
    pub fn go(&mut self, v: &Verse, motion: Motion) -> Result<()> {
        if (v.on, v.first) == (self.verse.on, self.verse.first) {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.verse, v.clone());
        let (old, new) = (v.sheet.seen(was.first, v.at.h), v.sheet.seen(v.first, v.at.h));
        let kids = self.visual.Children()?;
        self.strips.retain(|i, s| old.contains(i) || new.contains(i) || kids.Remove(&s.layer.visual).is_err());
        // From a place far away in the song they come from just outside of what is seen.
        let far = v.sheet.place(was.first, v.first).y - ANCHOR;
        let by = far.clamp(-v.at.h, v.at.h);
        for i in new {
            if !self.strips.contains_key(&i) {
                self.add(i, v.first, -by)?;
            }
        }
        self.arrange(Some(motion))
    }
    /// A line, for now `by` below its place and dark.
    fn add(&mut self, i: usize, first: usize, by: f32) -> Result<()> {
        let (k, v) = (self.scale, &self.verse);
        let r = v.sheet.place(i, first);
        let layer = self.gfx.layer()?;
        layer.paint(r.w, r.h + 2.0, k, |p| p.text(v.sheet.text(i), p.area(), Sheet::style(v.color)))?;
        layer.visual.SetCenterPoint(Vector3 { X: 0.0, Y: r.h * k / 2.0, Z: 0.0 })?;
        glide(&layer.visual, 0.0, ((r.y + by) * k).round(), None)?;
        scale(&layer.visual, None, SMALL, None, Duration::ZERO)?;
        fade(&layer.visual, None, 0.0, Duration::ZERO, Duration::ZERO)?;
        let mask = self.edges(&layer.visual)?;
        let b = self.gfx.compositor.CreateMaskBrush()?;
        b.SetSource(layer.brush())?;
        b.SetMask(&mask)?;
        layer.visual.SetBrush(&b)?;
        self.visual.Children()?.InsertAtTop(&layer.visual)?;
        self.strips.insert(i, Strip { layer, mask });
        Ok(())
    }
    /// The edges stay where they are while the line passes through them.
    fn edges(&self, line: &SpriteVisual) -> Result<CompositionLinearGradientBrush> {
        let (c, h) = (&self.gfx.compositor, self.verse.at.h);
        let g = c.CreateLinearGradientBrush()?;
        g.SetMappingMode(CompositionMappingMode::Absolute)?;
        g.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        g.SetEndPoint(Vector2 { X: 0.0, Y: h * self.scale })?;
        for (at, a) in [(0.0, 0.0), (SOFT.0 / h, 1.0), (1.0 - SOFT.1 / h, 1.0), (1.0, 0.0)] {
            g.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?)?;
        }
        let e = c.CreateExpressionAnimationWithExpression(h!("Vector2(0, -v.Offset.Y)"))?;
        e.SetReferenceParameter(h!("v"), line)?;
        g.StartAnimation(h!("Offset"), &e)?;
        Ok(g)
    }
    /// Send every line to its place, in its light.
    fn arrange(&self, motion: Option<Motion>) -> Result<()> {
        let v = &self.verse;
        for (i, s) in &self.strips {
            let on = motion.and_then(|m| m.verse_up(i.saturating_sub(v.first)));
            let time = motion.map_or(Duration::ZERO, |m| m.verse_in());
            glide(&s.layer.visual, 0.0, (v.sheet.place(*i, v.first).y * self.scale).round(), on)?;
            scale(&s.layer.visual, None, if v.on == Some(*i) { 1.0 } else { SMALL }, on, Duration::ZERO)?;
            fade(&s.layer.visual, None, v.light(*i), time, Duration::ZERO)?;
        }
        Ok(())
    }
}
