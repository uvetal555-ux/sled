//! Snowball on the bar: what it notices, and how it moves. `smooth_core::pet` decides what it does, `views::pet` paints it. Between
//! two movements nothing runs, and while it sleeps or cannot be seen there are none.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::lately;
use crate::state::State;
use crate::views::pet as paint;
use crate::views::topic;
use smooth_compose::gfx::{Gfx, Layer};
use smooth_compose::glass::{go, put, span};
use smooth_compose::play;
use smooth_core::color::Palette;
use smooth_core::config::Island;
use smooth_core::pet::{Feel, Gesture, Mood, Sway};
use smooth_core::Rect;
use smooth_motion::Spring;
use smooth_platform::{self as os, util};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// After so many seconds without a key or the mouse it falls asleep.
const AWAY: u32 = 300;
/// How often it looks whether somebody is back, in milliseconds.
const PEEK: u64 = 5000;
/// Claude writes often, so what it wrote is looked at only this much later.
const SETTLE: u64 = 1500;
const CHEER: u64 = 1700;

/// What it knows about the world.
#[derive(Clone, Copy, Debug, Default)]
pub struct Senses {
    /// Claude Code is at work.
    pub works: bool,
    pub away: bool,
    pub cheer: bool,
}
/// What the app keeps for it.
#[derive(Default)]
pub struct Keeper {
    on: bool,
    /// Whether it can be seen, and whether what Claude does was looked at since.
    seen: bool,
    looked: bool,
    watch: Option<os::files::Watch>,
    mood: Option<Mood>,
    /// How many things it has done in this mood.
    done: u32,
}

impl App {
    /// See how it feels before anything is painted.
    pub fn look_after_pet(&mut self) {
        let on = self.st.cfg.ai.pet && self.st.cfg.bar.zone(Island::Ai).is_some();
        if on != self.pet.on {
            self.pet = Keeper { on, ..Default::default() };
            self.st.pet = Senses::default();
            [Tick::Pet, Tick::Work, Tick::Cheer].into_iter().for_each(|t| self.cancel(t));
        }
        if !on {
            return;
        }
        let (was, now) = (self.pet.mood, paint::mood(&self.st));
        if was != now {
            (self.pet.mood, self.pet.done) = (now, 0);
            self.dirty |= topic::LIMITS;
            self.later(Tick::Pet, 80);
        }
    }
    /// Once everything is painted: nothing goes on for one that nobody can see.
    pub fn look_for_pet(&mut self) {
        let sees = self.pet.on && self.shows(|i| i == Island::Ai);
        let was = std::mem::replace(&mut self.pet.seen, sees);
        if !self.pet.seen {
            if was {
                [Tick::Pet, Tick::Work].into_iter().for_each(|t| self.cancel(t));
            }
            self.pet.looked = false;
            return;
        }
        if !was {
            self.watch_claude();
            self.after(Tick::Work, 0);
        }
        if !self.waiting(Tick::Pet) {
            self.after(Tick::Pet, 1000);
        }
    }
    /// Claude Code may be used for the first time only later.
    fn watch_claude(&mut self) {
        if self.pet.watch.is_none() {
            let link = self.link.clone();
            self.pet.watch = lately::projects().and_then(|d| os::files::watch_all(&d, move || link.send(Msg::Written)));
            if self.pet.watch.is_some() {
                self.after(Tick::Work, 0);
            }
        }
    }
    /// Whether it moves to what is playing.
    pub fn pet_dances(&self) -> bool {
        self.pet.on && self.pet.mood.is_some_and(|m| m.dances()) && self.screens.iter().any(|s| s.has_pet())
    }
    /// Claude has answered, or there is enough again.
    pub fn cheer_up(&mut self) {
        if !self.pet.on {
            return;
        }
        self.st.pet.cheer = true;
        self.later(Tick::Cheer, CHEER);
    }
    pub fn pet_calms_down(&mut self) {
        self.st.pet.cheer = false;
    }
    pub fn pet_moves(&mut self) {
        self.watch_claude();
        self.st.pet.away = util::idle_seconds() >= AWAY;
        let next = self.pet.mood.filter(|m| m.asleep == paint::mood(&self.st).is_some_and(|n| n.asleep)).and_then(|m| m.next(self.pet.done));
        let Some((g, ms)) = next.filter(|_| !self.motion.reduced && !self.st.saving()) else { return self.after(Tick::Pet, PEEK) };
        self.pet.done = self.pet.done.wrapping_add(1);
        for s in &self.screens {
            s.pet(g, self.motion.hop());
        }
        self.after(Tick::Pet, ms);
    }
    /// Claude has written something.
    pub fn pet_hears(&mut self) {
        if self.pet.seen {
            self.after(Tick::Work, SETTLE);
        }
    }
    pub fn look_at_work(&mut self) {
        let link = self.link.clone();
        let anew = !std::mem::replace(&mut self.pet.looked, true);
        util::thread("work", move || link.send(Msg::Work(lately::look(anew))));
    }
    pub fn work(&mut self, w: lately::Work) {
        if !self.pet.seen {
            return;
        }
        self.st.pet.works = w.works;
        if w.answered {
            self.cheer_up();
        }
        if w.works {
            // It may be over without a word.
            self.after(Tick::Work, 60_000);
        }
    }
}

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}
/// Go through these values from where it is. The times are shares of the whole.
fn keys(v: &impl Interface, name: &HSTRING, all: &[(f32, f32)], time: Duration) -> Result<()> {
    let v: CompositionObject = v.cast()?;
    let c = v.Compositor()?;
    let soft = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.45, Y: 0.0 }, Vector2 { X: 0.55, Y: 1.0 })?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, x) in all {
        a.InsertKeyFrameWithEasingFunction(*t, *x, &soft)?;
    }
    a.SetDuration(span(time))?;
    v.StartAnimation(name, &a)
}
/// Reach a value evenly, as the next one comes right after it.
fn glide(v: &impl Interface, name: &HSTRING, to: f32, time: Duration) -> Result<()> {
    let v: CompositionObject = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateLinearEasingFunction()?)?;
    a.SetDuration(span(time))?;
    v.StartAnimation(name, &a)
}

/// Its parts on the screen. Sizes are physical pixels.
pub struct Pet {
    pub visual: ContainerVisual,
    /// What sways: the body with the eyes.
    whole: ContainerVisual,
    body: Layer,
    eyes: Layer,
    desk: Layer,
    paws: [Layer; 2],
    drop: Layer,
    scale: f32,
    worn: Option<(Mood, Palette)>,
    sway: Cell<Sway>,
    /// It is in the middle of a jump.
    jumps: Cell<Option<Instant>>,
}
impl Pet {
    pub fn new(gfx: &Rc<Gfx>, r: Rect, k: f32) -> Result<Pet> {
        let c = &gfx.compositor;
        let (visual, whole) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        for v in [&visual, &whole] {
            v.SetSize(Vector2 { X: r.w, Y: r.h })?;
        }
        visual.SetOffset(v3(r.x, r.y))?;
        whole.SetCenterPoint(v3(r.w / 2.0, (paint::GROUND * k).round()))?;
        let layer = |host: &ContainerVisual, at: Rect| -> Result<Layer> {
            let l = gfx.layer()?;
            l.visual.SetOffset(v3((at.x * k).round(), (at.y * k).round()))?;
            l.visual.SetCenterPoint(v3(at.w * k / 2.0, at.h * k / 2.0))?;
            host.Children()?.InsertAtTop(&l.visual)?;
            Ok(l)
        };
        visual.Children()?.InsertAtTop(&whole)?;
        let body = layer(&whole, Rect { x: 0.0, y: 0.0, w: paint::W, h: paint::H })?;
        let eyes = layer(&whole, paint::EYES)?;
        let desk = layer(&visual, paint::DESK)?;
        let paws = [layer(&visual, paint::PAWS[0])?, layer(&visual, paint::PAWS[1])?];
        let drop = layer(&visual, paint::DROP)?;
        drop.visual.SetOpacity(0.0)?;
        Ok(Pet { visual, whole, body, eyes, desk, paws, drop, scale: k, worn: None, sway: Cell::default(), jumps: Cell::new(None) })
    }
    /// Look like this. `on`: how it gets into another posture, `None` at once.
    pub fn wear(&mut self, m: Mood, c: &Palette, on: Option<Spring>) -> Result<()> {
        if self.worn.as_ref().is_some_and(|w| w.0 == m && w.1 == *c) && !self.body.stale() {
            return Ok(());
        }
        let k = self.scale;
        // One that has just come stands as it feels.
        let on = on.filter(|_| self.worn.is_some());
        self.body.paint(paint::W, paint::H, k, |p| paint::body(p, &m, c))?;
        self.eyes.paint(paint::EYES.w, paint::EYES.h, k, |p| paint::eyes(p, &m, c))?;
        self.desk.paint(paint::DESK.w, paint::DESK.h, k, |p| paint::desk(p, c))?;
        for l in &self.paws {
            l.paint(paint::PAWS[0].w, paint::PAWS[0].h, k, |p| paint::paw(p, &m, c))?;
        }
        self.drop.paint(paint::DROP.w, paint::DROP.h, k, |p| paint::drop(p))?;
        for l in [&self.desk, &self.paws[0], &self.paws[1]] {
            l.visual.SetIsVisible(m.works)?;
        }
        // The new face opens its eyes.
        if on.is_some() {
            keys(&self.eyes.visual, h!("Scale.Y"), &[(0.0, 0.08), (1.0, 1.0)], Duration::from_millis(120))?;
        }
        // Without strength it sinks down.
        let (wide, high) = Self::posture(&m);
        go(&self.whole, h!("Scale.X"), None, wide, on, Duration::ZERO)?;
        go(&self.whole, h!("Scale.Y"), None, high, on, Duration::ZERO)?;
        if !m.dances() {
            self.jumps.set(None);
            self.rest(on)?;
        }
        self.worn = Some((m, *c));
        Ok(())
    }
    fn posture(m: &Mood) -> (f32, f32) {
        match m.feel {
            Feel::Spent => (1.08, 0.84),
            _ if m.asleep => (1.05, 0.92),
            Feel::Scared => (0.95, 0.96),
            _ => (1.0, 1.0),
        }
    }
    /// Back to where it stands.
    fn rest(&self, on: Option<Spring>) -> Result<()> {
        for n in [h!("Offset.X"), h!("Offset.Y"), h!("RotationAngleInDegrees")] {
            go(&self.whole, n, None, 0.0, on, Duration::ZERO)?;
        }
        match on {
            Some(_) => Ok(()),
            None => put(&self.drop.visual, h!("Opacity"), 0.0),
        }
    }
    /// The loudness of the bands. It is reached in `time`.
    pub fn hear(&self, v: &[f32; 5], time: Duration) -> Result<()> {
        let Some((m, _)) = &self.worn else { return Ok(()) };
        let quiet = *v == [0.0; 5];
        if !m.dances() || self.jumps.get().is_some_and(|t| Instant::now() < t) {
            return Ok(());
        }
        let mut s = self.sway.get();
        let (up, side) = s.step(v);
        self.sway.set(if quiet { Sway::default() } else { s });
        // The head goes over to the other side in the time of a few steps.
        let slow = time.mul_f32(if quiet { 1.0 } else { 2.5 });
        glide(&self.whole, h!("Offset.Y"), -up * 2.4 * self.scale, time)?;
        glide(&self.whole, h!("RotationAngleInDegrees"), side * 8.0, slow)?;
        glide(&self.whole, h!("Scale.Y"), if quiet { Self::posture(m).1 } else { 0.97 + up * 0.07 }, time)
    }
    /// Move once. `hop`: how long a hop takes, nothing where they are not wanted.
    pub fn act(&self, g: Gesture, hop: Duration) -> Result<()> {
        let (k, ms) = (self.scale, Duration::from_millis);
        let eyes = &self.eyes.visual;
        let look = |far: f32| {
            let x = (paint::EYES.x * k).round();
            let far = far * k;
            keys(eyes, h!("Offset.X"), &[(0.12, x - far), (0.42, x - far), (0.56, x + far), (0.86, x + far), (1.0, x)], ms(1500))
        };
        match g {
            Gesture::Blink => keys(eyes, h!("Scale.Y"), &[(0.4, 0.08), (1.0, 1.0)], ms(190)),
            Gesture::Glance => look(1.8),
            Gesture::Type => {
                let taps = [
                    &[(0.0, 0.0), (0.12, -1.6), (0.24, 0.0), (0.5, 0.0), (0.62, -1.6), (0.74, 0.0), (1.0, 0.0)],
                    &[(0.0, 0.0), (0.26, 0.0), (0.38, -1.6), (0.5, 0.0), (0.76, 0.0), (0.88, -1.6), (1.0, 0.0)],
                ];
                for ((l, r), t) in self.paws.iter().zip(paint::PAWS).zip(taps) {
                    let y = (r.y * k).round();
                    keys(&l.visual, h!("Offset.Y"), &t.map(|(t, v)| (t, y + v * k)), ms(900))?;
                }
                Ok(())
            }
            Gesture::Fret => {
                let y = (paint::DROP.y * k).round();
                keys(&self.drop.visual, h!("Opacity"), &[(0.0, 0.0), (0.2, 1.0), (0.75, 1.0), (1.0, 0.0)], ms(1700))?;
                keys(&self.drop.visual, h!("Offset.Y"), &[(0.0, y - 1.0 * k), (0.4, y), (1.0, y + 5.0 * k)], ms(1700))?;
                look(2.0)
            }
            Gesture::Shiver => {
                let shakes: Vec<_> = (1..=12).map(|i| (i as f32 / 12.0, if i == 12 { 0.0 } else { (i % 2 * 2 - 1) as f32 * 0.9 * k })).collect();
                keys(&self.whole, h!("Offset.X"), &shakes, ms(620))
            }
            Gesture::Sigh => {
                let high = self.worn.as_ref().map_or(1.0, |w| Self::posture(&w.0).1);
                keys(&self.whole, h!("Scale.Y"), &[(0.35, high * 1.07), (1.0, high)], ms(1900))
            }
            Gesture::Cheer => {
                if hop.is_zero() {
                    return Ok(());
                }
                // It is heavier than an icon, and jumps up straight.
                let time = hop.mul_f32(1.4);
                glide(&self.whole, h!("RotationAngleInDegrees"), 0.0, ms(120))?;
                self.jumps.set(Some(Instant::now() + time));
                play::hop(&self.whole.cast()?, (0.0, -6.0 * k), time)
            }
        }
    }
}

impl State {
    /// Whether an agent of another program is at work.
    pub fn agents_work(&self) -> bool {
        self.agents.iter().flatten().any(|a| a.phase == smooth_core::agents::Phase::Working)
    }
}
