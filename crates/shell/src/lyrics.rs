//! The words of the song in Home. They are looked up while Home is open, and at no other time.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::ui::Out;
use crate::views::topic;
use smooth_compose::lyrics::{Sheet, Verse};
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
use smooth_core::lyrics::{choose, current, exact, names, similar, Line};
use smooth_core::Rect;
use smooth_platform as os;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A line lights up this much before it is sung, so that it is there in time.
const LEAD: f64 = 0.2;
/// After looking elsewhere in the song, go back to where it is.
const BACK: Duration = Duration::from_secs(4);
/// Ask again after the network failed.
const AGAIN: Duration = Duration::from_secs(60);
/// Shorter is a jingle, longer is a concert or a talk.
const SONG: std::ops::RangeInclusive<f64> = 30.0..=900.0;
const KEPT: usize = 30;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    title: String,
    artist: String,
    seconds: f64,
}
impl Song {
    fn of(t: &os::media::Track) -> Option<Song> {
        (SONG.contains(&t.duration) && !t.title.is_empty()).then(|| Song { title: t.title.clone(), artist: t.artist.clone(), seconds: t.duration })
    }
    /// Players are not always sure how long a song is.
    fn same(&self, o: &Song) -> bool {
        self.title == o.title && self.artist == o.artist && (self.seconds - o.seconds).abs() < 2.0
    }
}

#[derive(Default)]
pub struct Lyrics {
    song: Option<Song>,
    lines: Rc<Vec<Line>>,
    looking: bool,
    /// There were words a moment ago; the panel does not shrink before it is known that there are none now.
    held: bool,
    failed: Option<Instant>,
    /// The line somebody has turned to, and until when.
    peek: Option<(usize, Instant)>,
    sheet: RefCell<Option<Rc<Sheet>>>,
    known: VecDeque<(Song, Rc<Vec<Line>>)>,
}
impl Lyrics {
    /// Is there a place for them in Home?
    pub fn shown(&self, st: &State) -> bool {
        let song = st.track.as_ref().and_then(Song::of);
        let mine = matches!((&self.song, &song), (Some(a), Some(b)) if a.same(b));
        st.cfg.home.lyrics && song.is_some() && if mine { !self.lines.is_empty() || self.looking && self.held } else { self.held }
    }
    /// The typeface has changed.
    pub fn reset(&self) {
        self.sheet.take();
    }
    fn now(&self, st: &State) -> Option<usize> {
        current(&self.lines, st.track.as_ref()?.now() + LEAD)
    }
    pub fn verse(&self, st: &State, sh: &Shared, at: Rect, color: Color) -> Option<Verse> {
        if self.lines.is_empty() {
            return None;
        }
        let sheet = self.sheet.borrow_mut().get_or_insert_with(|| Sheet::new(sh, self.lines.iter().map(|l| l.text.as_str()), at.w)).clone();
        let on = self.now(st);
        let first = self.peek.map(|p| p.0).or(on).unwrap_or(0).min(self.lines.len() - 1);
        Some(Verse { at, sheet, on, first, color })
    }
    pub fn line(&self, i: usize) -> Option<&Line> {
        self.lines.get(i)
    }
    /// Words for a picture of the program.
    pub fn demo(st: &State, lines: Vec<Line>) -> Lyrics {
        Lyrics { song: st.track.as_ref().and_then(Song::of), lines: Rc::new(lines), held: true, ..Default::default() }
    }
    fn take(&mut self, lines: Rc<Vec<Line>>) {
        self.held = !lines.is_empty();
        (self.lines, self.looking, self.peek) = (lines, false, None);
        self.sheet.take();
    }
}

/// Nothing when the network failed.
fn look_up(link: &Link, song: Song) {
    let link = link.clone();
    os::util::thread("lyrics", move || {
        let ask = || {
            let mut failed = false;
            let mut get = |url: String| match os::web::get(&url) {
                Ok(t) => t,
                Err(e) => {
                    failed |= !os::web::missing(&e);
                    String::new()
                }
            };
            let all = names(&song.title, &song.artist);
            for n in &all {
                for url in [exact(n, song.seconds), similar(n)] {
                    let lines = choose(&get(url), n, song.seconds);
                    if !lines.is_empty() {
                        return Some(lines);
                    }
                }
            }
            (!failed).then(Vec::new)
        };
        let lines = ask();
        link.send(Msg::Lyrics(song, lines));
    });
}

impl App {
    /// See to it that the words of the song are there while Home is open, and know when the next line comes.
    pub fn sing(&mut self) {
        self.cancel(Tick::Lyrics);
        let home = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home) && self.st.cfg.home.media && self.st.cfg.home.lyrics;
        let Some(song) = self.st.track.as_ref().filter(|_| home).and_then(Song::of) else { return };
        let now = Instant::now();
        let l = &mut self.st.lyrics;
        let new = !l.song.as_ref().is_some_and(|s| s.same(&song));
        if new || l.failed.is_some_and(|t| now >= t) {
            let known = l.known.iter().find(|k| k.0.same(&song)).map(|k| k.1.clone());
            (l.song, l.failed) = (Some(song.clone()), None);
            match known {
                Some(lines) => l.take(lines),
                None => {
                    let held = l.held;
                    l.take(Default::default());
                    (l.held, l.looking) = (held, true);
                    look_up(&self.link, song);
                }
            }
            // What has just been painted did not know of this.
            return self.after(Tick::Lyrics, 0);
        }
        let mut next = l.peek.map(|p| p.1);
        if let Some(t) = self.st.track.as_ref().filter(|t| t.playing) {
            let at = t.now() + LEAD;
            if let Some(line) = l.lines.get(l.lines.partition_point(|l| l.at <= at)) {
                let then = now + Duration::from_secs_f64((line.at - at).max(0.0) + 0.005);
                next = Some(next.map_or(then, |n| n.min(then)));
            }
        }
        if let Some(t) = next {
            self.at(Tick::Lyrics, t);
        }
    }
    pub fn next_line(&mut self) {
        self.st.lyrics.peek.take_if(|p| Instant::now() >= p.1);
        self.dirty |= topic::MEDIA;
    }
    pub fn sung(&mut self, song: Song, lines: Option<Vec<Line>>) {
        let l = &mut self.st.lyrics;
        let failed = lines.is_none().then(|| Instant::now() + AGAIN);
        let lines = Rc::new(lines.unwrap_or_default());
        if failed.is_none() {
            l.known.push_front((song.clone(), lines.clone()));
            l.known.truncate(KEPT);
        }
        if l.song.as_ref().is_some_and(|s| s.same(&song)) {
            l.take(lines);
            l.failed = failed;
            self.dirty |= topic::MEDIA;
        }
    }
    /// The place in the song was chosen by hand.
    pub fn sing_from(&mut self, at: f64) {
        self.st.lyrics.peek = None;
        if let Some(t) = &mut self.st.track {
            (t.position, t.at) = (at, Instant::now());
        }
        self.dirty |= topic::MEDIA;
    }
    /// The wheel turns over the words. `false` when it is not over them.
    pub fn leaf(&mut self, n: usize, slot: Slot, delta: i32, (x, y): (f32, f32)) -> bool {
        let Some(s) = self.screens[n].surface(slot) else { return false };
        let over = |o: &Out| o.lyrics.as_ref().is_some_and(|v| s.local(x, y).is_some_and(|(x, y)| v.at.contains(x, y)));
        if !over(&s.page.out) {
            return false;
        }
        // Fine wheels send many small steps.
        self.turned += delta;
        let steps = self.turned / 60;
        self.turned -= steps * 60;
        let l = &self.st.lyrics;
        if steps != 0 && !l.lines.is_empty() {
            let from = l.peek.map(|p| p.0).or(l.now(&self.st)).unwrap_or(0) as i32;
            let to = (from - steps).clamp(0, l.lines.len() as i32 - 1) as usize;
            self.st.lyrics.peek = Some((to, Instant::now() + BACK));
            self.dirty |= topic::MEDIA;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_the_song_again() {
        let s = |seconds| Song { title: "Lanterns".into(), artist: "The Quiet Hours".into(), seconds };
        assert!(s(200.0).same(&s(201.4)) && !s(200.0).same(&s(204.0)));
        assert!(!s(200.0).same(&Song { title: "Other".into(), ..s(200.0) }));
    }
}
