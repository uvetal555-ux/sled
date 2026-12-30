//! What an app offers when the pointer rests on its icon: the game played last, what was opened with it, and what
//! the program itself can do. Alone for an app that is closed, below its windows for one that is open.
use crate::icons::{COVER, INSIDE};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::offers::{day, Offer, Offers};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Cmd, Track};

const WIDTH: f32 = 300.0;
const EDGE: f32 = 10.0;
const ROW: f32 = 36.0;
/// Steam's wide pictures are 460×215.
const ART: f32 = 131.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Title,
    Track,
    /// The game played last, large.
    Game,
    Older(usize),
    Recent(usize),
    Task(usize),
    Sound,
    Microphone,
    Line,
}

fn known<'a>(st: &'a State, id: &str) -> Option<&'a Offers> {
    st.offers.get(id).filter(|j| st.cfg.bar.offers && !j.is_empty())
}
/// The music of a player that has no window at the moment.
fn track<'a>(st: &'a State, id: &str) -> Option<&'a Track> {
    let t = st.track.as_ref().filter(|_| st.cfg.bar.offers && st.cfg.home.media)?;
    let exe = st.app(id).map_or("", |a| a.target.as_str());
    smooth_core::tasks::media_owner(&t.app, std::iter::once((id, id, exe))).map(|_| t)
}
/// Is there anything to show for a closed app?
pub fn any(st: &State, id: &str) -> bool {
    known(st, id).is_some() || track(st, id).is_some()
}

fn height(st: &State, id: &str, p: Piece) -> f32 {
    match p {
        Piece::Title => 32.0,
        Piece::Track => 60.0,
        Piece::Game => 54.0 + if known(st, id).is_some_and(|j| j.games.first().is_some_and(|g| g.cover.is_some())) { ART } else { 0.0 },
        Piece::Line => 13.0,
        _ => ROW,
    }
}
fn total(st: &State, id: &str, v: &[Piece]) -> f32 {
    v.iter().map(|p| height(st, id, *p)).sum()
}
/// What can be silenced right now.
fn switches(j: &Offers) -> impl Iterator<Item = Piece> {
    j.sound.iter().map(|_| Piece::Sound).chain(j.microphone.iter().map(|_| Piece::Microphone)).collect::<Vec<_>>().into_iter()
}
/// For a closed app, as much as there is room for.
fn pieces(st: &State, id: &str, room: f32) -> Vec<Piece> {
    let none = Offers::default();
    let j = known(st, id).unwrap_or(&none);
    let mut groups: Vec<Vec<Piece>> = vec![];
    if track(st, id).is_some() {
        groups.push(vec![Piece::Track]);
    }
    if !j.games.is_empty() {
        groups.push(std::iter::once(Piece::Game).chain((1..j.games.len().min(4)).map(Piece::Older)).collect());
    }
    groups.push((0..j.recent.len().min(5)).map(Piece::Recent).collect());
    groups.push((0..j.tasks.len().min(if j.games.is_empty() { 5 } else { 3 })).map(Piece::Task).collect());
    groups.push(switches(j).collect());
    groups.retain(|g| !g.is_empty());
    let mut v = vec![Piece::Title];
    v.extend(groups.join(&Piece::Line));
    while v.len() > 2 && total(st, id, &v) > room || v.last() == Some(&Piece::Line) {
        v.pop();
    }
    v
}
pub fn size(st: &State, id: &str, max: f32) -> (f32, f32) {
    let edges = EDGE * 2.0;
    (WIDTH, (total(st, id, &pieces(st, id, max - edges)) + edges).min(max))
}
pub fn draw(ui: &mut Ui, id: &str) {
    let mut a = ui.p.area().inset(EDGE, EDGE);
    for p in pieces(ui.st, id, a.h + 0.5) {
        let r = a.cut_top(height(ui.st, id, p));
        piece(ui, id, p, r);
    }
}

/// Below the windows of an open app: a few of them, in as many columns as there are windows.
pub fn below(st: &State, id: &str, columns: usize) -> Vec<Piece> {
    let Some(j) = known(st, id) else { return vec![] };
    let n = if columns == 1 { 3 } else { columns.max(2) };
    if !j.games.is_empty() {
        return (0..j.games.len().min(n)).map(Piece::Older).chain(switches(j)).collect();
    }
    // What the program can do has a place of its own next to what was opened.
    let files = j.recent.len().min(n - usize::from(!j.tasks.is_empty()));
    (0..files).map(Piece::Recent).chain((0..j.tasks.len().min(n - files)).map(Piece::Task)).chain(switches(j)).collect()
}
pub fn below_height(v: &[Piece], columns: usize) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        9.0 + v.len().div_ceil(columns.max(1)) as f32 * ROW
    }
}
pub fn draw_below(ui: &mut Ui, id: &str, v: &[Piece], mut a: Rect, columns: usize) {
    let line = a.cut_top(9.0);
    ui.p.fill(rect(line.x + 8.0, line.y + 3.0, line.w - 16.0, 1.0), 0.0, ui.c.line);
    for row in v.chunks(columns.max(1)) {
        for (p, r) in row.iter().zip(a.cut_top(ROW).columns(columns.max(1), 6.0)) {
            piece(ui, id, *p, r);
        }
    }
}

fn piece(ui: &mut Ui, id: &str, p: Piece, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let none = Offers::default();
    let j = known(st, id).unwrap_or(&none);
    match p {
        Piece::Title => ui.text(&st.app_name(id), rect(r.x + 8.0, r.y, r.w - 16.0, 26.0), 15.0, 600, c.text),
        Piece::Line => ui.p.fill(rect(r.x + 8.0, r.cy(), r.w - 16.0, 1.0), 0.0, c.line),
        Piece::Track => {
            let Some(t) = track(st, id) else { return };
            let mut q = r.inset(8.0, 6.0);
            let pic = q.cut_left(48.0);
            match &st.cover {
                Some(b) => ui.p.image(&b.1, pic, 10.0, 1.0),
                None => ui.p.fill(pic, 10.0, c.card),
            }
            q.cut_left(12.0);
            let (glyph, label) = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
            let b = q.cut_right(36.0).center(36.0, 36.0);
            ui.p.circle(b.cx(), b.cy(), 18.0, c.track);
            ui.icon_button(b, glyph, label, Act::Media(Cmd::Toggle));
            q.cut_right(8.0);
            ui.text(&t.title, rect(q.x, q.y + 5.0, q.w, 19.0), 13.0, 600, c.text);
            ui.text(&t.artist, rect(q.x, q.y + 25.0, q.w, 17.0), 12.0, 400, c.dim);
        }
        Piece::Game => {
            let Some(game) = j.games.first() else { return };
            let mut q = r;
            if let Some(f) = &game.cover {
                let art = q.cut_top(ART);
                match st.icon(&format!("{COVER}{f}")) {
                    Some(b) => ui.p.image(&b, art, 14.0, 1.0),
                    None => ui.p.fill(art, 14.0, c.card),
                }
            }
            let mut q = q.inset(8.0, 0.0);
            let play = tr("Play it");
            let w = ui.p.measure(play, 13.0, 600) + 32.0;
            let b = q.cut_right(w).center(w, 32.0);
            ui.p.fill(b, 14.0, c.accent);
            ui.center(play, b, 13.0, 600, c.on_accent);
            q.cut_right(10.0);
            if game.cover.is_none() {
                ui.picture(&IconRef::App(game.id.clone()), q.cut_left(32.0).center(32.0, 32.0));
                q.cut_left(10.0);
            }
            ui.text(&game.name, rect(q.x, q.y + 8.0, q.w, 20.0), 13.5, 600, c.text);
            ui.text(&day(game.at, st.today()), rect(q.x, q.y + 28.0, q.w, 17.0), 12.0, 400, c.dim);
            // One button, picture and all.
            ui.spot(r, &format!("{play}: {}", game.name), 14.0, Act::Launch(game.id.clone()));
        }
        Piece::Older(n) => {
            let Some(game) = j.games.get(n) else { return };
            let q = row(ui, r, &game.name, &day(game.at, st.today()), Act::Launch(game.id.clone()));
            ui.picture(&IconRef::App(game.id.clone()), q);
        }
        Piece::Sound => {
            let Some((exe, muted)) = &j.sound else { return };
            let (sign, label) = if *muted { (g::MUTE, tr("Unmute")) } else { (g::VOLUME[3], tr("Mute")) };
            let q = row(ui, r, label, "", Act::MuteApp(exe.clone(), !muted));
            ui.p.icon(sign, q, 16.0, if *muted { c.warn } else { c.dim });
        }
        Piece::Microphone => {
            let Some((exes, quiet)) = &j.microphone else { return };
            let (sign, label) = if *quiet { (g::MIC_OFF, tr("Turn the microphone on")) } else { (g::MIC, tr("Turn the microphone off")) };
            let q = row(ui, r, label, "", Act::Deafen(exes.clone(), !quiet));
            ui.p.icon(sign, q, 16.0, if *quiet { c.warn } else { c.dim });
        }
        Piece::Recent(n) | Piece::Task(n) => {
            let recent = matches!(p, Piece::Recent(_));
            let Some(one) = if recent { &j.recent } else { &j.tasks }.get(n) else { return };
            let q = row(ui, r, &one.title, "", Act::Offered(id.into(), one.clone()));
            if let Some(sign) = one.sign {
                ui.p.icon(sign, q, 16.0, c.dim);
            } else if let Some(b) = st.icon(&picture_of(one)) {
                ui.p.image_fit(&b, q, 1.0);
            } else if recent {
                ui.p.icon(g::FILE, q, 15.0, c.dim);
            } else {
                ui.picture(&IconRef::App(id.into()), q);
            }
        }
    }
}
/// A picture of its own if the list names one; otherwise that of whatever it opens.
fn picture_of(j: &Offer) -> String {
    match &j.icon {
        (f, _) if f.is_empty() => j.target.clone(),
        (f, n) => format!("{INSIDE}{n},{f}"),
    }
}
/// Returns the place for the picture.
fn row(ui: &mut Ui, r: Rect, name: &str, right: &str, act: Act) -> Rect {
    ui.spot(r.inset(0.0, 1.0), name, 10.0, act);
    let mut q = r.inset(8.0, 0.0);
    let pic = q.cut_left(22.0).center(20.0, 20.0);
    q.cut_left(10.0);
    if !right.is_empty() {
        let w = ui.p.measure(right, 12.0, 400) + 4.0;
        ui.right(right, q.cut_right(w), 12.0, 400, ui.c.dim);
        q.cut_right(8.0);
    }
    ui.text(name, q, 13.0, 400, ui.c.text);
    pic
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::offers::Game;

    fn example(games: usize, recent: usize, tasks: usize) -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let j = Offer { title: "x".into(), target: r"C:\x".into(), ..Default::default() };
        let game = Game { cover: Some("x".into()), ..Default::default() };
        st.offers.insert("a".into(), Offers { games: vec![game; games], recent: vec![j.clone(); recent], tasks: vec![j; tasks], ..Default::default() });
        st
    }

    #[test]
    fn groups_have_a_line_between_them_and_nothing_hangs_over() {
        use Piece::*;
        assert_eq!(pieces(&example(2, 0, 9), "a", 900.0), [Title, Game, Older(1), Line, Task(0), Task(1), Task(2)]);
        assert_eq!(pieces(&example(0, 1, 1), "a", 900.0), [Title, Recent(0), Line, Task(0)]);
        for room in 100..500 {
            let st = example(0, 5, 5);
            let v = pieces(&st, "a", room as f32);
            assert!(total(&st, "a", &v) <= room as f32 && v.last() != Some(&Line), "{room}: {v:?}");
        }
    }
    #[test]
    fn below_the_windows_there_is_always_room_for_what_the_program_does() {
        use Piece::*;
        assert_eq!(below(&example(0, 9, 2), "a", 1), [Recent(0), Recent(1), Task(0)]);
        assert_eq!(below(&example(0, 9, 0), "a", 1), [Recent(0), Recent(1), Recent(2)]);
        assert_eq!(below(&example(0, 0, 9), "a", 4), [Task(0), Task(1), Task(2), Task(3)]);
        assert_eq!(below(&example(4, 0, 9), "a", 2), [Older(0), Older(1)]);
    }
    #[test]
    fn what_can_be_silenced_comes_last_and_takes_no_room_from_the_rest() {
        use Piece::*;
        let mut st = example(0, 9, 2);
        let j = st.offers.get_mut("a").unwrap();
        (j.sound, j.microphone) = (Some(("x".into(), false)), Some((vec!["x".into()], true)));
        assert_eq!(below(&st, "a", 1), [Recent(0), Recent(1), Task(0), Sound, Microphone]);
        let v = pieces(&st, "a", 900.0);
        assert_eq!(v[v.len() - 3..], [Line, Sound, Microphone]);
        let only = Offers { sound: Some(("x".into(), true)), ..Default::default() };
        st.offers.insert("a".into(), only);
        assert!(any(&st, "a"));
    }
    #[test]
    fn whoever_wants_no_previews_still_gets_what_the_program_offers() {
        let mut st = example(0, 2, 2);
        let ctx = Ctx { apps: 9, monitor: 0, w: 1600.0, h: 900.0 };
        st.wins = vec![smooth_platform::wins::Win { hwnd: 1, title: "x".into(), aumid: String::new(), exe: r"C:\x.exe".into(), pid: 1, minimized: false, monitor: 0 }];
        st.owner.insert(1, "a".into());
        let height = |st: &State| crate::views::widgets::size(st, ctx, &What::Windows("a".into())).1;
        let with = height(&st);
        st.bare = true;
        assert_eq!(height(&st), size(&st, "a", 900.0 - 90.0).1);
        assert!(height(&st) != with);
    }
    #[test]
    fn says_nothing_when_told_not_to_or_when_there_is_nothing() {
        let mut st = example(1, 1, 1);
        assert!(any(&st, "a") && !any(&st, "b"));
        st.cfg.bar.offers = false;
        assert!(!any(&st, "a") && below(&st, "a", 1).is_empty());
        assert!(!any(&example(0, 0, 0), "a"));
    }
    #[test]
    fn music_without_a_window_belongs_to_its_player_only() {
        let mut st = example(0, 0, 0);
        st.apps = vec![smooth_platform::apps::App { id: "Music".into(), target: r"C:\Apps\Player.exe".into(), ..Default::default() }];
        st.track = Some(Track {
            app: "player.exe".into(),
            title: String::new(),
            artist: String::new(),
            cover: None,
            playing: false,
            position: 0.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: false,
            sources: 1,
            source: Some(0),
        });
        assert!(any(&st, "Music") && !any(&st, "a"));
        st.cfg.home.media = false;
        assert!(!any(&st, "Music"));
    }
}
