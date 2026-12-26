//! What a week was like: the hours of each day, the programs, the music.
use crate::state::*;
use crate::ui::*;
use smooth_core::date::hours;
use smooth_core::i18n::{capital, dates, plural, tr, weekday, weekday_short};
use smooth_core::week::Recap;
use smooth_core::{rect, Rect};

const W: f32 = 620.0;
const PAD: f32 = 24.0;
const LINES: usize = 5;
const LINE: f32 = 42.0;
const BARS: f32 = 148.0;
/// Heading, lines, and what stands out at the end.
const LISTS: f32 = 30.0 + LINES as f32 * LINE + 14.0 + 44.0;

pub fn size(_: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 94.0 + 16.0 + BARS + 22.0 + LISTS).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let r = st.recap();
    let mut a = ui.p.area().inset(PAD, PAD);
    head(ui, a.cut_top(94.0), &r);
    a.cut_top(16.0);
    bars(ui, a.cut_top(BARS), &r);
    a.cut_top(22.0);
    let [left, right] = a.columns(2, 28.0)[..] else { return };
    apps(ui, left, &r);
    songs(ui, right, &r);
    ui.p.fill(rect(a.cx(), a.y + 4.0, 1.0, a.h - 4.0), 0.0, c.line);
}

fn head(ui: &mut Ui, mut a: Rect, r: &Recap) {
    let (st, c) = (ui.st, ui.c);
    let mut top = a.cut_top(30.0);
    ui.icon_button(top.cut_right(30.0), g::CLOSE, tr("Close"), Act::Close);
    top.cut_right(8.0);
    let next = top.cut_right(30.0);
    if st.week_at < 0 {
        ui.icon_button(next, g::RIGHT, tr("Next week"), Act::Week(st.week_at + 1));
    }
    let known = |w: i64| [st.screen.days.keys().next(), st.heard.days.keys().next()].into_iter().flatten().any(|d| *d < st.week(w).key());
    let previous = top.cut_right(30.0);
    if known(st.week_at) && st.week_at > -7 {
        ui.icon_button(previous, g::LEFT, tr("Previous week"), Act::Week(st.week_at - 1));
    }
    ui.text(&dates(r.first, r.first.add(6)), top, 13.0, 600, c.dim);
    ui.text(&hours(r.total), rect(a.x, a.y, a.w, 42.0), 34.0, 600, c.text);
    ui.text(&compared(st, r), rect(a.x, a.y + 44.0, a.w, 20.0), 13.0, 400, c.dim);
}

/// How the week was next to the one before it.
fn compared(st: &State, r: &Recap) -> String {
    let Some(before) = r.before.filter(|_| st.week_at < 0) else {
        return if st.week_at == 0 { tr("at the computer so far this week") } else { tr("at the computer") }.into();
    };
    match r.total - before {
        d if d.abs() < 1800 => tr("at the computer, about as long as the week before").into(),
        d if d > 0 => tr("at the computer, {} more than the week before").replace("{}", &hours(d)),
        d => tr("at the computer, {} less than the week before").replace("{}", &hours(-d)),
    }
}

fn bars(ui: &mut Ui, a: Rect, r: &Recap) {
    let c = ui.c;
    let most = r.days.iter().copied().max().unwrap_or(0).max(3600) as f32;
    for (i, q) in a.columns(7, 10.0).into_iter().enumerate() {
        let (secs, best) = (r.days[i], r.longest() == Some(i));
        let day = r.first.add(i as i64).weekday();
        let track = rect(q.x, q.y + 20.0, q.w, q.h - 44.0);
        let h = if secs > 0 { (track.h * secs as f32 / most).max(10.0) } else { 4.0 };
        let bar = rect(track.x, track.bottom() - h, track.w, h);
        ui.p.fill(
            bar,
            h.min(20.0) / 2.0,
            if best {
                c.accent
            } else if secs > 0 {
                c.accent.alpha(0.38)
            } else {
                c.track
            },
        );
        if secs > 0 {
            let time = format!("{}:{:02}", secs / 3600, secs / 60 % 60);
            ui.center(&time, rect(q.x, bar.y - 20.0, q.w, 16.0), 11.5, if best { 600 } else { 400 }, if best { c.text } else { c.dim });
        }
        let name = weekday_short(day).trim_end_matches('.');
        ui.center(name, rect(q.x, q.bottom() - 18.0, q.w, 16.0), 11.5, if best { 600 } else { 400 }, if best { c.text } else { c.faint });
    }
}

fn apps(ui: &mut Ui, mut a: Rect, r: &Recap) {
    let (st, c) = (ui.st, ui.c);
    ui.text(tr("Programs"), a.cut_top(22.0), 13.0, 600, c.text);
    a.cut_top(8.0);
    let mut end = a.cut_bottom(44.0);
    if let Some(i) = r.longest() {
        fact(ui, &mut end, tr("The longest day"), &format!("{}, {}", capital(weekday(r.first.add(i as i64).weekday())), hours(r.days[i])));
    }
    if r.apps.is_empty() {
        ui.text(tr("Nothing recorded that week"), a.cut_top(LINE), 13.0, 400, c.faint);
    }
    for (id, secs) in r.apps.iter().take(LINES) {
        let mut q = a.cut_top(LINE);
        ui.picture(&IconRef::App(id.clone()), q.cut_left(28.0).center(26.0, 26.0));
        q.cut_left(12.0);
        let time = hours(*secs);
        let w = ui.p.measure(&time, 12.5, 400) + 4.0;
        ui.right(&time, q.cut_right(w), 12.5, 400, c.dim);
        q.cut_right(8.0);
        ui.text(&st.app_name(id), q, 13.0, 400, c.text);
    }
}

fn songs(ui: &mut Ui, mut a: Rect, r: &Recap) {
    let (st, c) = (ui.st, ui.c);
    let mut h = a.cut_top(22.0);
    if r.music > 0 {
        ui.right(&hours(r.music), h.cut_right(110.0), 12.5, 400, c.dim);
    }
    ui.text(tr("Music"), h, 13.0, 600, c.text);
    a.cut_top(8.0);
    let mut end = a.cut_bottom(44.0);
    if let Some((who, secs)) = &r.singer {
        fact(ui, &mut end, tr("Listened to the longest"), &format!("{who}, {}", hours(*secs)));
    }
    if r.songs.is_empty() {
        let why = if !st.heard.days.is_empty() {
            tr("Nothing recorded that week")
        } else if st.cfg.home.heard {
            tr("What you listen to is counted from now on. It will be here once there is something to show.")
        } else {
            tr("Remembering music is switched off in the settings.")
        };
        ui.para(why, a, 13.0, c.faint);
    }
    for s in r.songs.iter().take(LINES) {
        let mut q = a.cut_top(LINE);
        let times = plural(s.plays as u64, "play", "plays", ["raz", "razy", "razy"]);
        let w = ui.p.measure(&times, 12.5, 400) + 4.0;
        ui.right(&times, q.cut_right(w), 12.5, 400, c.dim);
        q.cut_right(8.0);
        if s.artist.is_empty() {
            ui.text(&s.title, q, 13.0, 400, c.text);
        } else {
            ui.text(&s.title, rect(q.x, q.y + 3.0, q.w, 18.0), 13.0, 400, c.text);
            ui.text(&s.artist, rect(q.x, q.y + 21.0, q.w, 16.0), 11.5, 400, c.faint);
        }
    }
}

/// Something worth knowing, with what it is above it.
fn fact(ui: &Ui, a: &mut Rect, name: &str, what: &str) {
    ui.text(name, a.cut_top(18.0), 11.5, 400, ui.c.faint);
    ui.text(what, a.cut_top(22.0), 13.5, 600, ui.c.text);
}
