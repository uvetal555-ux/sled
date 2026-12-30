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
use smooth_core::songs::{entries, Tune, Words};
use smooth_core::words::{current, Line};
use smooth_core::Rect;
use smooth_platform as os;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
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
/// Counts the songs that were asked for. Only the last one matters.
static ASKED: AtomicU32 = AtomicU32::new(0);

pub fn is_song(t: &os::media::Track) -> bool {
    SONG.contains(&t.duration) && !t.title.is_empty()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    title: String,
    artist: String,
    seconds: f64,
}
impl Song {
    fn of(t: &os::media::Track) -> Option<Song> {
        is_song(t).then(|| Song { title: t.title.clone(), artist: t.artist.clone(), seconds: t.duration })
    }
    /// Players are not always sure how long a song is.
    fn same(&self, o: &Song) -> bool {
        self.title == o.title && self.artist == o.artist && (self.seconds - o.seconds).abs() < 2.0
    }
}

#[derive(Default)]
pub struct Lyrics {
    song: Option<Song>,
    words: Rc<Words>,
    looking: bool,
    /// There were words a moment ago; the panel does not shrink before it is known that there are none now.
    held: bool,
    failed: Option<Instant>,
    /// The line somebody has turned to, and until when.
    peek: Option<(usize, Instant)>,
    /// Where nobody knows the times: how far the words are from the guess, since somebody has turned to the right ones.
    shift: f64,
    sheet: RefCell<Option<Rc<Sheet>>>,
    known: VecDeque<(Song, Rc<Words>)>,
}
impl Lyrics {
    /// Is there a place for them in Home?
    pub fn shown(&self, st: &State) -> bool {
        let song = st.track.as_ref().and_then(Song::of);
        let mine = matches!((&self.song, &song), (Some(a), Some(b)) if a.same(b));
        st.cfg.home.lyrics && song.is_some() && if mine { !self.words.lines.is_empty() || self.looking && self.held } else { self.held }
    }
    /// The typeface has changed.
    pub fn reset(&self) {
        self.sheet.take();
    }
    fn now(&self, st: &State) -> Option<usize> {
        current(&self.words.lines, st.track.as_ref()?.now() + LEAD + self.shift)
    }
    pub fn verse(&self, st: &State, sh: &Shared, at: Rect, color: Color) -> Option<Verse> {
        let Words { lines, timed } = &*self.words;
        if lines.is_empty() {
            return None;
        }
        let sheet = self.sheet.borrow_mut().get_or_insert_with(|| Sheet::new(sh, lines.iter().map(|l| l.text.as_str()), at.w)).clone();
        let on = self.now(st);
        let first = self.peek.map(|p| p.0).or(on).unwrap_or(0).min(lines.len() - 1);
        Some(Verse { at, sheet, on: on.filter(|_| *timed), first, color, free: !timed })
    }
    /// A line that is a way to its place in the song.
    pub fn line(&self, i: usize) -> Option<&Line> {
        self.words.lines.get(i).filter(|_| self.words.timed)
    }
    /// Words for a picture of the program.
    pub fn demo(st: &State, lines: Vec<Line>) -> Lyrics {
        Lyrics { song: st.track.as_ref().and_then(Song::of), words: Rc::new(Words { lines, timed: true }), held: true, ..Default::default() }
    }
    /// The same words for the pill, which shows one line at a time. A guess would be wrong there half of the time. An
    /// empty list: there are none.
    pub fn sung(&self, t: &os::media::Track) -> Option<Arc<[smooth_core::lyrics::Line]>> {
        if !self.song.as_ref().zip(Song::of(t)).is_some_and(|(a, b)| a.same(&b)) || self.looking && self.words.lines.is_empty() {
            return None;
        }
        let lines = self.words.lines.iter().filter(|_| self.words.timed);
        Some(lines.map(|l| smooth_core::lyrics::Line { at: (l.at - LEAD).max(0.0), text: l.text.clone() }).collect())
    }
    fn take(&mut self, words: Rc<Words>) {
        self.held = !words.lines.is_empty();
        (self.words, self.looking, self.peek, self.shift) = (words, false, None, 0.0);
        self.sheet.take();
    }
}

/// It also tells whether the network has failed and there may be more. Words with the times of the singer end the search, others wait for better ones.
fn look_up(link: &Link, song: Song, patience: Duration) {
    let link = link.clone();
    let mine = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    os::util::thread("lyrics", move || {
        std::thread::sleep(patience);
        let tune = Tune::new(&song.title, &song.artist, song.seconds);
        let (mut found, mut best, mut failed) = (vec![], None, false);
        for url in tune.questions() {
            // Somebody skips through songs.
            if ASKED.load(Ordering::Relaxed) != mine {
                return;
            }
            match os::web::get(&url) {
                Ok(t) => found.extend(entries(&t)),
                Err(e) => {
                    failed |= !os::web::missing(&e);
                    continue;
                }
            }
            best = tune.choose(&found);
            if best.as_ref().is_some_and(|w| w.timed) {
                break;
            }
        }
        let words = best.unwrap_or_default();
        failed &= !words.timed;
        link.send(Msg::Lyrics(song, words, failed));
    });
}

impl App {
    /// See to it that the words of the song are there while somebody can see them, and know when the next line comes.
    pub fn sing(&mut self) {
        self.cancel(Tick::Words);
        let cfg = &self.st.cfg;
        let card = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Home) => cfg.home.media,
            Some(What::Player) => true,
            _ => false,
        };
        let panel = card && (cfg.home.lyrics || cfg.pill.lyrics && self.st.music().is_some());
        let pill = cfg.pill.lyrics && !self.run.hands_off && self.sees_music() && self.st.music().is_some_and(|t| t.playing);
        let Some(song) = self.st.track.as_ref().filter(|_| panel || pill).and_then(Song::of) else { return };
        let now = Instant::now();
        let l = &mut self.st.words;
        let new = !l.song.as_ref().is_some_and(|s| s.same(&song));
        if new || l.failed.is_some_and(|t| now >= t) {
            let known = l.known.iter().find(|k| k.0.same(&song)).map(|k| k.1.clone());
            (l.song, l.failed) = (Some(song.clone()), None);
            match known {
                Some(words) => l.take(words),
                None => {
                    // The second time, what there is stays until there is something better.
                    if new {
                        let held = l.held;
                        l.take(Default::default());
                        l.held = held;
                    }
                    l.looking = true;
                    // Whoever skips through a list with the pill in view wants none of them.
                    look_up(&self.link, song, if panel { Duration::ZERO } else { Duration::from_millis(1200) });
                }
            }
            // What has just been painted did not know of this.
            return self.after(Tick::Words, 0);
        }
        // The pill has a clock of its own.
        if !panel {
            return;
        }
        let mut next = l.peek.map(|p| p.1);
        if let Some(t) = self.st.track.as_ref().filter(|t| t.playing) {
            let at = t.now() + LEAD + l.shift;
            if let Some(line) = l.words.lines.get(l.words.lines.partition_point(|l| l.at <= at)) {
                let then = now + Duration::from_secs_f64((line.at - at).max(0.0) + 0.005);
                next = Some(next.map_or(then, |n| n.min(then)));
            }
        }
        if let Some(t) = next {
            self.at(Tick::Words, t);
        }
    }
    pub fn next_words(&mut self) {
        self.st.words.peek.take_if(|p| Instant::now() >= p.1);
        self.lyrics();
        self.dirty |= topic::MEDIA;
    }
    pub fn sung(&mut self, song: Song, words: Words, failed: bool) {
        let l = &mut self.st.words;
        let words = Rc::new(words);
        if !failed {
            l.known.push_front((song.clone(), words.clone()));
            l.known.truncate(KEPT);
        }
        if l.song.as_ref().is_some_and(|s| s.same(&song)) {
            // Those that are there may already be in their place.
            if words.timed || words.lines != l.words.lines && !(failed && words.lines.is_empty()) {
                l.take(words);
            }
            l.held = !l.words.lines.is_empty();
            (l.looking, l.failed) = (false, failed.then(|| Instant::now() + AGAIN));
            self.lyrics();
            self.dirty |= topic::MEDIA;
        }
    }
    /// The place in the song was chosen by hand.
    pub fn sing_from(&mut self, at: f64) {
        self.st.words.peek = None;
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
        let l = &self.st.words;
        if steps != 0 && !l.words.lines.is_empty() {
            let from = l.peek.map(|p| p.0).or(l.now(&self.st)).unwrap_or(0) as i32;
            let to = (from - steps).clamp(0, l.words.lines.len() as i32 - 1) as usize;
            let now = self.st.track.as_ref().map(|t| t.now() + LEAD);
            let l = &mut self.st.words;
            match now {
                // The song goes on from here. A little more, so that it is not the line before.
                Some(now) if !l.words.timed => l.shift = l.words.lines[to].at - now + 0.01,
                _ => l.peek = Some((to, Instant::now() + BACK)),
            }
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
    #[test]
    fn the_pill_gets_the_lines_of_this_song_only_and_no_guesses() {
        let track = |title: &str| os::media::Track {
            app: "player.exe".into(),
            title: title.into(),
            artist: "The Quiet Hours".into(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 200.0,
            at: Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: true,
            sources: 1,
            source: None,
        };
        let line = |at, text: &str| Line { at, text: text.into() };
        let (now, other) = (track("Lanterns"), track("Harbour"));
        let mut l = Lyrics { song: Song::of(&now), looking: true, ..Default::default() };
        assert!(l.sung(&now).is_none(), "nobody knows yet");
        l.take(Rc::new(Words { lines: vec![line(0.1, "First"), line(12.0, "Second")], timed: true }));
        let said: Vec<_> = l.sung(&now).unwrap().iter().map(|l| (l.at, l.text.clone())).collect();
        assert_eq!(said, [(0.0, "First".into()), (12.0 - LEAD, "Second".into())]);
        assert!(l.sung(&other).is_none());
        l.take(Rc::new(Words { lines: vec![line(0.0, "First")], timed: false }));
        assert!(l.sung(&now).unwrap().is_empty(), "it would be a guess");
        l.take(Default::default());
        assert!(l.sung(&now).unwrap().is_empty());
    }
}
