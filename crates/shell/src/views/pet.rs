//! Snowball: a fluffy ball of snow with two ears and a scarf. It is painted in parts, as they move on their own (`crate::pet`).
use crate::own_pet::Own;
use crate::state::State;
use smooth_compose::painter::{Align, Painter, TextStyle};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::Showing;
use smooth_core::own_pet::Face;
use smooth_core::pet::{Around, Feel, Mood};
use smooth_core::usage::{seats, Plan};
use smooth_core::{config::Number, rect, Rect};

pub const W: f32 = 30.0;
pub const H: f32 = 32.0;
/// Where it stands.
pub const GROUND: f32 = 29.0;
/// Where a picture of one's own is.
pub const OWN: Rect = Rect { x: 0.0, y: 1.0, w: 30.0, h: 30.0 };
/// The parts that move apart from the body: where they are on the whole.
pub const EYES: Rect = Rect { x: 8.0, y: 12.0, w: 14.0, h: 10.0 };
pub const DESK: Rect = Rect { x: 5.0, y: 22.0, w: 20.0, h: 9.0 };
pub const PAWS: [Rect; 2] = [Rect { x: 8.5, y: 20.0, w: 5.0, h: 5.0 }, Rect { x: 16.5, y: 20.0, w: 5.0, h: 5.0 }];
pub const DROP: Rect = Rect { x: 24.0, y: 6.0, w: 5.0, h: 7.0 };

/// How it feels right now. `None`: nobody wants it.
pub fn mood(st: &State) -> Option<Mood> {
    if !st.cfg.ai.pet {
        return None;
    }
    let now = smooth_platform::util::now();
    // Of the accounts on the bar, whatever the bar shows of them.
    let on_bar = st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 == Showing::Bar);
    // Where there is only a balance, it is enough until it is gone.
    let gone = |p: &Plan| p.balance.as_ref().map(|b| if b.amount > 0.0 { 0.0 } else { 100.0 });
    let used = on_bar.filter_map(|(p, _)| p.main(Number::Fullest, now).map(|w| w.used).or_else(|| gone(p))).fold(0.0, f32::max);
    let music = st.track.as_ref().is_some_and(|t| t.playing);
    Some(Mood::new(Around { used, works: st.pet.works || st.agents_work(), music, away: st.pet.away, cheer: st.pet.cheer }))
}

/// Whether one's own picture for the music moves already.
pub fn dances_itself(o: &Own, m: &Mood) -> bool {
    let s = o.pick(m).0;
    s.face == Face::Music && s.moves()
}

struct Coat {
    snow: Color,
    shade: Color,
    ink: Color,
    scarf: Color,
}
fn coat(m: &Mood, c: &Palette) -> Coat {
    let scarf = match m.feel {
        Feel::Calm => c.accent,
        Feel::Uneasy => c.warn,
        Feel::Scared | Feel::Spent => c.bad,
    };
    if c.edge.is_some() {
        return Coat { snow: c.text, shade: c.text, ink: c.solid, scarf };
    }
    // White on light glass would not be seen.
    let (snow, shade) = if c.dark { (rgb(0xe6eef9), rgb(0xb5c8e2)) } else { (rgb(0xc6d8ef), rgb(0x8fabcf)) };
    let grey = if m.feel == Feel::Spent { 0.35 } else { 0.0 };
    Coat { snow: snow.mix(rgb(0x8b93a1), grey), shade: shade.mix(rgb(0x6d7583), grey), ink: rgb(0x25304a), scarf }
}

/// An ellipse, leaning by `lean` radians. `fluff`: how much its edge goes in and out.
fn blob(x: f32, y: f32, (rx, ry): (f32, f32), lean: f32, fluff: f32) -> Vec<(f32, f32)> {
    let (s, c) = lean.sin_cos();
    (0..88)
        .map(|i| {
            let a = i as f32 / 88.0 * std::f32::consts::TAU;
            let k = 1.0 + fluff * (a * 12.0).cos();
            let (u, v) = (a.cos() * rx * k, a.sin() * ry * k);
            (x + u * c - v * s, y + u * s + v * c)
        })
        .collect()
}

/// All that sways: feet, ears, body, scarf, mouth, and what it has on its head.
pub fn body(p: &Painter, m: &Mood, c: &Palette) {
    let (k, a) = (coat(m, c), p.area());
    let shape = |b: Vec<(f32, f32)>, col| p.contours(&[b], a, col);
    // Ears hang when it sleeps or has nothing left, and lie back in fear.
    let lean: f32 = if m.asleep || m.feel == Feel::Spent {
        1.15
    } else if m.feel == Feel::Scared {
        0.75
    } else {
        0.28
    };
    for side in [-1.0f32, 1.0] {
        let (s, l) = (lean.sin(), lean.cos());
        let (x, y) = (15.0 + side * (4.6 + 4.4 * s), 11.6 - 4.6 * l);
        shape(blob(x, y, (2.5, 4.6), side * lean, 0.0), k.snow);
        shape(blob(x, y + 0.5, (1.1, 2.9), side * lean, 0.0), k.shade);
        shape(blob(15.0 + side * 4.0, 28.0, (2.9, 1.7), 0.0, 0.0), k.shade);
    }
    shape(blob(15.0, 18.7, (10.3, 9.3), 0.0, 0.022), k.shade);
    shape(blob(15.0, 17.9, (9.9, 8.5), 0.0, 0.022), k.snow);
    if m.music {
        // Between the ears, down to the cheeks.
        p.arc(15.0, 17.2, 10.9, 1.7, -0.23, 0.23, k.ink.mix(c.text, if c.dark { 0.35 } else { 0.0 }));
        for x in [2.4, 23.8] {
            p.fill(rect(x, 13.8, 3.8, 6.6), 1.8, c.accent);
        }
    }
    if c.edge.is_none() && m.feel != Feel::Spent {
        for x in [8.8, 21.2] {
            shape(blob(x, 20.2, (1.6, 1.0), 0.0, 0.0), rgb(0xf08ca0).alpha(0.55));
        }
    }
    match m.feel {
        _ if m.asleep => p.circle(15.0, 20.6, 0.7, k.ink),
        Feel::Scared => shape(blob(15.0, 21.0, (1.2, 1.5), 0.0, 0.0), k.ink),
        Feel::Uneasy => p.fill(rect(13.4, 20.3, 3.2, 1.1), 0.55, k.ink),
        Feel::Spent => p.arc(15.0, 22.2, 1.7, 1.0, -0.2, 0.2, k.ink),
        Feel::Calm if m.cheer => shape(blob(15.0, 20.7, (1.7, 1.4), 0.0, 0.0), k.ink),
        Feel::Calm => p.arc(15.0, 19.2, 1.7, 1.0, 0.3, 0.7, k.ink),
    }
    p.fill(rect(6.6, 22.7, 16.8, 3.2), 1.6, k.scarf);
    p.fill(rect(18.2, 24.0, 3.3, 5.0), 1.1, k.scarf.mix(Color::BLACK, 0.18));
    if m.asleep {
        for (t, r) in [("z", rect(17.5, 0.5, 6.0, 8.0)), ("z", rect(23.0, -2.0, 5.0, 7.0))] {
            p.text(t, r, TextStyle { size: if r.w > 5.5 { 8.0 } else { 6.5 }, weight: 700, color: c.text, align: Align::Left, wrap: false });
        }
    }
}
/// In a picture of their own, so that they can blink and look around.
pub fn eyes(p: &Painter, m: &Mood, c: &Palette) {
    let (k, a) = (coat(m, c), p.area());
    for x in [3.1, 10.9] {
        let y = 4.6;
        if m.asleep {
            p.arc(x, y - 0.4, 1.6, 1.1, 0.28, 0.72, k.ink);
        } else if m.feel == Feel::Spent {
            p.fill(rect(x - 1.7, y, 3.4, 1.1), 0.55, k.ink);
        } else if m.cheer {
            p.arc(x, y + 1.0, 1.7, 1.2, -0.24, 0.24, k.ink);
        } else if m.feel == Feel::Scared {
            p.circle(x, y, 2.9, if c.edge.is_some() { k.ink } else { Color::WHITE });
            p.circle(x, y, 1.2, if c.edge.is_some() { k.snow } else { k.ink });
        } else {
            // At work it looks down at its hands.
            let y = if m.works { y + 0.9 } else { y };
            p.contours(&[blob(x, y, (1.45, 1.9), 0.0, 0.0)], a, k.ink);
            p.circle(x + 0.5, y - 0.8, 0.55, k.snow);
            if m.feel == Feel::Uneasy {
                let side = if x < 7.0 { 1.0 } else { -1.0 };
                p.contours(&[blob(x, 1.2, (1.7, 0.5), -0.35 * side, 0.0)], a, k.ink);
            }
        }
    }
}
/// The back of a small computer.
pub fn desk(p: &Painter, c: &Palette) {
    let a = p.area();
    let (lid, base) = if c.edge.is_some() { (c.solid, c.text) } else { (rgb(0x46536c), rgb(0x2f3a50)) };
    p.fill(rect(2.5, 0.5, a.w - 5.0, 7.5), 1.6, lid);
    p.fill(rect(0.0, 7.2, a.w, 1.6), 0.8, base);
    p.circle(a.w / 2.0, 4.2, 1.1, c.accent);
}
pub fn paw(p: &Painter, m: &Mood, c: &Palette) {
    let k = coat(m, c);
    p.circle(2.5, 2.5, 2.3, k.shade);
    p.circle(2.3, 2.2, 1.7, k.snow);
}
pub fn drop(p: &Painter) {
    let point = (0..=40).map(|i| {
        let a = i as f32 / 40.0 * std::f32::consts::TAU;
        // Round below, pointed above.
        (2.5 + 1.9 * a.sin() * (a / 2.0).sin(), 3.6 - 2.8 * a.cos())
    });
    p.contours(&[point.collect()], p.area(), rgb(0x5cb2f5));
}

/// All of it at rest, for pictures.
pub fn whole(p: &mut Painter, m: &Mood, c: &Palette, own: Option<&Own>, r: Rect) {
    p.inner(r, |p| {
        if let Some((s, _)) = own.map(|o| o.pick(m)) {
            return p.image_fit(&s.frames[0].0, OWN, 1.0);
        }
        body(p, m, c);
        p.inner(EYES, |p| eyes(p, m, c));
        if m.works {
            p.inner(DESK, |p| desk(p, c));
            PAWS.iter().for_each(|r| p.inner(*r, |p| paw(p, m, c)));
        }
        if m.feel == Feel::Uneasy && !m.asleep {
            p.inner(DROP, |p| drop(p));
        }
    });
}
