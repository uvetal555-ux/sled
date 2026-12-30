//! A copied text, and what it says in one's own language.
use crate::errands::Answer;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::grasp::TRANSLATOR;
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 460.0;
const PAD: f32 = 22.0;
const HEAD: f32 = 38.0;
const FOOT: f32 = 36.0;
/// Three lines of what was copied are enough to know it again.
const FROM: f32 = 52.0;
/// The translation scrolls when there is more of it than fits in here.
const MOST: f32 = 300.0;
const SIZE: f32 = 14.0;

fn said(st: &State) -> &str {
    match st.translation.as_ref().map(|t| &t.to) {
        Some(Answer::Here(t)) => t,
        Some(Answer::Failed) => tr("No translation came back. The service may be out of reach, or it has had enough for today."),
        _ => tr("Translating…"),
    }
}
fn from_height(st: &State, sh: &Shared) -> f32 {
    st.translation.as_ref().map_or(0.0, |t| sh.measure(&t.from, 12.5, 400, Some(W - 2.0 * PAD)).1.ceil().min(FROM))
}
fn height(st: &State, sh: &Shared, w: f32) -> f32 {
    sh.measure(said(st), SIZE, 400, Some(w)).1.ceil() + 2.0
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    (W, (PAD + HEAD + from_height(st, sh) + 25.0 + height(st, sh, W - 2.0 * PAD).min(MOST) + 18.0 + FOOT + PAD - 4.0).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.translation else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    a.h += 4.0;
    let mut head = a.cut_top(HEAD);
    ui.icon_button(rect(head.right() - 26.0, head.y - 4.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(34.0);
    ui.text(tr("Translation"), rect(head.x, head.y, head.w, 24.0), 17.0, 600, c.text);
    let from = a.cut_top(from_height(st, ui.p.shared()));
    ui.p.text(&t.from, from, TextStyle { size: 12.5, weight: 400, align: Align::Left, color: c.dim, wrap: true });
    let line = a.cut_top(25.0);
    ui.p.fill(rect(line.x, line.cy(), line.w, 1.0), 0.0, c.line);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(18.0);
    ui.out.body = Some((a, height(st, ui.p.shared(), a.w)));
    let button = match &t.to {
        Answer::Here(text) => Some((tr("Copy"), Act::Copy(text.clone()))),
        Answer::Failed => Some((tr("Try again"), Act::Translate(t.from.clone()))),
        Answer::Waiting => None,
    };
    if let Some((label, act)) = button {
        let w = (ui.p.measure(label, 13.0, 600) + 36.0).max(92.0);
        ui.button(foot.cut_right(w), None, label, Kind::Primary, act);
        foot.cut_right(10.0);
    }
    ui.text(TRANSLATOR, foot, 12.0, 400, c.faint);
}
pub fn body(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let waiting = !matches!(st.translation.as_ref().map(|t| &t.to), Some(Answer::Here(_)));
    ui.para(said(st), a, SIZE, if waiting { c.dim } else { c.text });
}
