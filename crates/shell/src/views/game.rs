//! One of your own games that has been left alone for a while.
use crate::icons::COVER;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 400.0;
const PAD: f32 = 20.0;
const HEAD: f32 = 40.0;
/// Steam's wide pictures are 460×215.
const ART: f32 = (W - 2.0 * PAD) * 215.0 / 460.0;
const FOOT: f32 = 36.0;

pub fn size(_: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD + HEAD + ART + 14.0 + 46.0 + 16.0 + FOOT + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    ui.icon_button(rect(head.right() - 26.0, head.y - 4.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(34.0);
    ui.text(tr("What to play"), rect(head.x, head.y, head.w, 24.0), 17.0, 600, c.text);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(16.0);
    let Some(game) = st.shelf.game() else {
        if st.shelf.games.is_some() {
            ui.empty(a, g::GAMEPAD, tr("No games found"), tr("Games installed with Steam appear here"));
        }
        return;
    };
    let words = a.cut_bottom(46.0);
    a.cut_bottom(14.0);
    // On a low screen the picture gives way, in its own shape.
    let h = a.h.min(ART);
    let art = a.center(h * 460.0 / 215.0, h);
    match game.cover.as_ref().map(|f| st.icon(&format!("{COVER}{f}"))) {
        Some(Some(b)) => ui.p.image(&b, art, 14.0, 1.0),
        Some(None) => ui.p.fill(art, 14.0, c.card),
        None => {
            ui.p.fill(art, 14.0, c.card);
            ui.picture(&IconRef::App(game.id.clone()), art.center(64.0, 64.0));
        }
    }
    ui.text(&game.name, rect(words.x, words.y, words.w, 24.0), 17.0, 600, c.text);
    ui.text(&st.shelf.story(st.now), rect(words.x, words.y + 26.0, words.w, 18.0), 12.5, 400, c.dim);
    let play = tr("Play it");
    let w = (ui.p.measure(play, 13.0, 600) + 40.0).max(120.0);
    ui.button(foot.cut_right(w), None, play, Kind::Primary, Act::Launch(game.id.clone())).detail = game.name.clone();
    if st.shelf.games.as_ref().is_some_and(|v| v.len() > 1) {
        foot.cut_right(8.0);
        let other = tr("Another game");
        let w = ui.p.measure(other, 13.0, 600) + 32.0;
        ui.button(foot.cut_right(w), None, other, Kind::Normal, Act::NextGame);
    }
}
