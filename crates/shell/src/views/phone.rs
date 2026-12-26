//! One clipboard with an iPhone: the way to set it up, and whether it works.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Bitmap;
use smooth_core::color::rgb;
use smooth_core::date::minutes;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

const W: f32 = 540.0;
const PAD: f32 = 24.0;
const HEAD: f32 = 48.0;
const CODE: f32 = 184.0;
const FOOT: f32 = 36.0;
const TEXT: f32 = 13.5;

fn note() -> &'static str {
    tr("The iPhone has to be in the same network. What you copy goes straight to it, and nowhere else.")
}
fn lead() -> &'static str {
    tr("Copy on the iPhone, tap its back twice, paste here. And the other way round, without any questions.")
}
fn high(sh: &Shared, s: &str, size: f32) -> f32 {
    sh.measure(s, size, 400, Some(W - 2.0 * PAD)).1.ceil()
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let middle = if st.cfg.feeds.phone { CODE + 18.0 } else { high(sh, lead(), TEXT) + 10.0 };
    (W, (PAD * 2.0 + HEAD + 20.0 + middle + high(sh, note(), 12.5) + 20.0 + FOOT).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let p = &st.phone;
    let on = st.cfg.feeds.phone;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    ui.icon_button(rect(head.right() - 28.0, head.y - 4.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(36.0);
    ui.text(tr("One clipboard with the iPhone"), rect(head.x, head.y, head.w, 26.0), 19.0, 600, c.text);
    let (state, color) = match p {
        _ if !on => (tr("Off").to_string(), c.dim),
        Phone { failed: true, .. } => (tr("Another program has taken its place in the network").into(), c.bad),
        Phone { address: None, .. } => (tr("This computer is not in a network").into(), c.bad),
        Phone { met: Some(t), .. } => (tr("The iPhone was here at {}").replace("{}", &st.clock(minutes(*t))), c.dim),
        Phone { paired: true, .. } => (tr("Ready, waiting for the iPhone").into(), c.dim),
        _ => (tr("The iPhone has not been here yet").into(), c.dim),
    };
    ui.text(&state, rect(head.x, head.y + 28.0, head.w, 18.0), 12.5, 400, color);
    a.cut_top(20.0);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(20.0);
    if !on {
        let h = ui.para(lead(), a, TEXT, c.text);
        a.cut_top(h.ceil() + 10.0);
        ui.para(note(), a, 12.5, c.faint);
        let label = tr("Turn on");
        let w = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(foot.cut_right(w), None, label, Kind::Primary, Act::Set(Rc::new(|c| c.feeds.phone = true)));
        return;
    }
    let mut mid = a.cut_top(CODE);
    let square = mid.cut_left(CODE);
    // Black on white in both themes: not every camera reads it the other way round.
    ui.p.fill(square, 18.0, rgb(0xffffff));
    match p.address.as_deref().and_then(code) {
        Some(b) => ui.p.image(&b, square.inset(14.0, 14.0), 0.0, 1.0),
        None => ui.p.icon(g::OFFLINE, square, 34.0, rgb(0x9a9aa2)),
    }
    mid.cut_left(24.0);
    steps(ui, mid);
    a.cut_top(18.0);
    ui.para(note(), a, 12.5, c.faint);
    // The words, not the invisible button, line up with what is above.
    foot.x -= 13.0;
    foot.w += 13.0;
    let label = tr("New address");
    let w = ui.p.measure(label, 13.0, 600) + 26.0;
    ui.button(foot.cut_left(w), None, label, Kind::Quiet, Act::NewPhone).tip = Some(tr("The old one stops working, and the shortcut needs the new one").into());
    let label = tr("Turn off");
    let w = ui.p.measure(label, 13.0, 600) + 32.0;
    ui.button(foot.cut_right(w), None, label, Kind::Normal, Act::Set(Rc::new(|c| c.feeds.phone = false)));
}

fn steps(ui: &Ui, a: Rect) {
    let c = ui.c;
    let list = [
        tr("Point the camera of the iPhone at the code."),
        tr("Do what the page says. It takes a few minutes, once."),
        tr("From then on: copy, tap the back of the iPhone twice, paste. It works both ways."),
    ];
    let heights = list.map(|s| ui.p.height(s, TEXT, 400, a.w - 26.0).ceil());
    let gap = 14.0;
    let mut y = a.y + ((a.h - heights.iter().sum::<f32>() - gap * 2.0) / 2.0).max(0.0);
    for (i, (s, h)) in list.into_iter().zip(heights).enumerate() {
        ui.text(&(i + 1).to_string(), rect(a.x, y, 20.0, 19.0), TEXT, 600, c.accent);
        ui.para(s, rect(a.x + 26.0, y, a.w - 26.0, h), TEXT, c.text);
        y += h + gap;
    }
}

/// The address as a picture for a camera. Each square has many points, so that it stays sharp in any size.
fn code(address: &str) -> Option<Rc<Bitmap>> {
    const DOT: i32 = 12;
    let q = qrcodegen::QrCode::encode_text(address, qrcodegen::QrCodeEcc::Medium).ok()?;
    let side = q.size() * DOT;
    let bgra = (0..side * side).flat_map(|i| if q.get_module(i % side / DOT, i / side / DOT) { [0, 0, 0, 255] } else { [255; 4] }).collect();
    Some(Bitmap::new(side as u32, side as u32, bgra))
}
