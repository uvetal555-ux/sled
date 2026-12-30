//! Small things done on the side: telling when a program is done, finding a game to play, and making sense of what was
//! copied.
use crate::app::{file, App, Tick};
use crate::jobs::{Msg, Turn};
use crate::state::*;
use crate::views::topic;
use smooth_core::effort::{Bar, End, Process, Wait};
use smooth_core::grasp::{self, grasp, Grasp, Rates};
use smooth_core::i18n::{language_code, tr};
use smooth_core::library::{pick, story, Shelved};
use smooth_core::store;
use smooth_platform::tray::Pace;
use smooth_platform::{self as os, util};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// How often the programs somebody waits for are looked at.
const LOOK: u64 = 2000;

static LIBRARY: Turn = Turn::new();
static GRASP: Turn = Turn::new();
static TRANSLATION: Turn = Turn::new();

/// What comes back from the threads that do this.
pub enum Done {
    Work(Vec<Process>),
    Library(u64, Vec<Shelved>),
    /// A price that was copied, how much it is, and what that is in one's own money.
    Price(u64, String, String),
    Translated(u64, Option<String>),
}

/// Somebody wants to know when this program is done.
pub struct Awaited {
    wait: Wait,
    looked: Instant,
}
/// The games to choose from, those that were shown, and the one on show.
#[derive(Default)]
pub struct Shelf {
    pub games: Option<Vec<Shelved>>,
    seen: Vec<String>,
    pub at: Option<usize>,
}
impl Shelf {
    pub fn game(&self) -> Option<&Shelved> {
        self.games.as_ref()?.get(self.at?)
    }
    pub fn story(&self, now: i64) -> String {
        self.game().map_or(String::new(), |g| story(g, now))
    }
    pub fn turn(&mut self, now: i64, dice: u64) {
        let Some(all) = &self.games else { return };
        self.at = pick(all, &self.seen, now, dice);
        let Some(id) = self.at.map(|i| all[i].id.clone()) else { return };
        // Once everything has had its turn, it starts over.
        if self.seen.contains(&id) {
            self.seen.clear();
        }
        self.seen.push(id);
    }
    #[cfg(test)]
    pub fn of(games: Vec<Shelved>) -> Shelf {
        Shelf { games: Some(games), ..Default::default() }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Waiting,
    Here(String),
    Failed,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Translation {
    pub from: String,
    pub to: Answer,
}

/// The money of the settings, or that of the region Windows is set to.
pub fn money(st: &State) -> String {
    let own = &st.cfg.feeds.money;
    if own.is_empty() {
        util::currency()
    } else {
        own.clone()
    }
}

impl App {
    pub fn errand(&mut self, d: Done) {
        match d {
            Done::Work(all) => self.worked(&all),
            Done::Library(turn, games) if LIBRARY.counts(turn) => {
                self.st.shelf.games = Some(games);
                self.next_game();
            }
            Done::Price(turn, was, now) if GRASP.counts(turn) && self.may_offer() => self.offer_for(&now, &was, To::Price(now.clone())),
            Done::Translated(turn, text) if TRANSLATION.counts(turn) => {
                if let Some(t) = &mut self.st.translation {
                    t.to = text.map_or(Answer::Failed, Answer::Here);
                    self.dirty |= topic::VIEW;
                }
            }
            _ => {}
        }
    }

    // Is it done yet?

    /// Tell when it is done, or no longer.
    pub fn await_app(&mut self, id: String) {
        if self.st.awaited.remove(&id).is_none() {
            self.st.awaited.insert(id, Awaited { wait: Wait::default(), looked: Instant::now() });
            self.later(Tick::Awaited, 0);
        }
        self.dirty |= topic::VIEW;
    }
    /// Nothing runs for this unless somebody waits.
    pub fn look_at_awaited(&mut self) {
        self.tell_over();
        if !self.st.awaited.is_empty() {
            let link = self.link.clone();
            util::thread("work", move || link.send(Msg::Errand(Done::Work(os::stats::work()))));
        }
    }
    fn worked(&mut self, all: &[Process]) {
        let mut over = vec![];
        for id in self.st.awaited.keys().cloned().collect::<Vec<_>>() {
            let windows = self.windows_behind(&id);
            // The frame around a store app belongs to somebody else, and its own process is not known while it is out of sight.
            let roots: HashSet<u32> = self.st.wins.iter().filter(|w| windows.contains(&w.hwnd) && w.pid != 0).map(|w| w.pid).collect();
            let bar = bar(windows.iter().filter_map(|w| self.st.progress.get(w)).map(|p| (p.percent, p.pace)));
            let Some(a) = self.st.awaited.get_mut(&id) else { continue };
            let secs = a.looked.elapsed().as_secs_f64();
            a.looked = Instant::now();
            // Without a list there is nothing to be said about anybody.
            if !all.is_empty() && (a.wait.knows() || !roots.is_empty() || windows.is_empty()) {
                over.extend(a.wait.step(all, &roots, bar, secs).map(|end| (id, end)));
            }
        }
        for (id, end) in over {
            self.st.awaited.remove(&id);
            self.st.over.push((id, end));
        }
        self.tell_over();
    }
    /// Say which one is done: one after the other, and not to somebody whose only screen a game covers.
    fn tell_over(&mut self) {
        let hidden = self.game && self.screens.len() < 2;
        let busy = self.st.toast.as_ref().is_some_and(|t| matches!(t.to, To::App(_)));
        if !hidden && !busy && !self.st.over.is_empty() {
            let (id, end) = self.st.over.remove(0);
            self.is_done(id, end);
        }
        if !self.st.awaited.is_empty() || !self.st.over.is_empty() {
            self.later(Tick::Awaited, LOOK);
        }
    }
    fn is_done(&mut self, id: String, end: End) {
        let name = self.st.app_name(&id);
        let body = match end {
            End::Done => tr("Done"),
            End::Quiet => tr("Looks done: it has been quiet for a while"),
            End::Failed => tr("It has stopped with an error"),
            End::Closed => tr("It has closed"),
        };
        let _ = unsafe { windows::Win32::System::Diagnostics::Debug::MessageBeep(windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK) };
        self.say_long(&name, body, To::App(id.clone()));
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid) = (name, id);
        }
    }
    /// Its window, if there still is one. It is not started again for this.
    pub fn back_to(&mut self, id: &str) {
        self.dismiss(0);
        if !self.windows_behind(id).is_empty() {
            self.bring_any(id);
        }
    }

    // What to play.

    pub fn read_library(&mut self) {
        // The one from last time would only be in the way of the next.
        (self.st.shelf.games, self.st.shelf.at) = (None, None);
        let (link, turn) = (self.link.clone(), LIBRARY.next());
        util::thread("library", move || link.send(Msg::Errand(Done::Library(turn, os::apps::library()))));
    }
    pub fn next_game(&mut self) {
        // Which one it is has to be a surprise, not a secret.
        let dice = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100);
        self.st.shelf.turn(self.st.now, dice);
        self.dirty |= topic::VIEW;
    }

    // What was copied.

    /// Is it alright to say something about what was copied?
    fn may_offer(&self) -> bool {
        // Somebody's message is worth more than an offer of ours.
        let taken = self.st.toast.as_ref().is_some_and(|t| !matches!(t.to, To::Price(_) | To::Place(_) | To::Foreign(_)));
        !taken && !self.quiet() && !self.game && !os::privacy::shared()
    }
    /// Gone as soon as any other message: whoever copies a lot does not want it in the way.
    fn offer_for(&mut self, title: &str, body: &str, to: To) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = to;
        }
    }
    /// Offer something for a text that was just copied, if there is anything to offer.
    pub fn grasped(&mut self, text: &str) {
        let turn = GRASP.next();
        // An offer for what was copied before is of no use any more.
        if self.st.toast.take_if(|t| matches!(t.to, To::Price(_) | To::Place(_) | To::Foreign(_))).is_some() {
            self.dirty |= topic::NOTES;
        }
        let f = &self.st.cfg.feeds;
        let (prices, translate) = (f.prices, f.translate);
        if !(prices || translate) || !self.may_offer() {
            return;
        }
        let own = money(&self.st);
        match grasp(text, &own, language_code()) {
            Some(Grasp::Price(v, of)) if prices => {
                let (link, was, comma) = (self.link.clone(), text.trim().to_string(), util::decimal_comma());
                util::thread("rates", move || {
                    if let Some(now) = rates().and_then(|r| r.turn(v, of, &own)) {
                        link.send(Msg::Errand(Done::Price(turn, was, format!("≈ {}", grasp::amount(now, &own, comma)))));
                    }
                });
            }
            Some(Grasp::Place(url)) if prices => self.offer_for(tr("An address"), text.trim(), To::Place(url)),
            Some(Grasp::Foreign) if translate => self.offer_for(tr("In another language"), text.trim(), To::Foreign(text.trim().into())),
            _ => {}
        }
    }
    /// Only ever after a click: this sends the text to somebody else.
    pub fn translate(&mut self, text: String, monitor: isize) {
        self.dismiss(0);
        let (link, turn, from) = (self.link.clone(), TRANSLATION.next(), text.clone());
        self.st.translation = Some(Translation { from: text, to: Answer::Waiting });
        if self.panel() != Some(&What::Translation) {
            self.open(What::Translation, Some(monitor), None);
        }
        self.dirty |= topic::VIEW;
        util::thread("translate", move || {
            let one = |p: &String| os::web::get(&grasp::translation_url(p)).ok().and_then(|t| grasp::translated(&t));
            let all: Option<Vec<String>> = grasp::pieces(&from).iter().map(one).collect();
            link.send(Msg::Errand(Done::Translated(turn, all.map(|v| v.join("\n")))));
        });
    }
}

/// What all windows of a program together say about how far it is.
fn bar(all: impl Iterator<Item = (u8, Pace)>) -> Option<Bar> {
    all.map(|(percent, pace)| match pace {
        Pace::Failed => Bar::Failed,
        Pace::Paused => Bar::Paused,
        Pace::Going => Bar::Going(percent),
        Pace::Endless => Bar::Endless,
    })
    // As long as one still goes on, nothing is over.
    .min_by_key(|b| match b {
        Bar::Going(p) if *p < 100 => *p,
        Bar::Endless => 100,
        Bar::Paused => 101,
        Bar::Failed => 102,
        Bar::Going(_) => 103,
    })
}

/// The rates of today, asked for at most once a day, or older ones without a network.
fn rates() -> Option<Rates> {
    // Whoever comes while somebody asks waits for the same answer.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let kept = file("rates.json");
    let old: Rates = if kept.exists() { store::load(&kept) } else { Rates::default() };
    let now = util::now();
    if old.fresh(now) {
        return Some(old).filter(|r| r.usable(now));
    }
    if let Some(new) = os::web::get(grasp::RATES).ok().and_then(|t| Rates::read(&t, now)) {
        let _ = store::save(&kept, &new);
        return Some(new);
    }
    let old = Rates { failed: now, ..old };
    let _ = store::save(&kept, &old);
    Some(old).filter(|r| r.usable(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_window_at_work_is_enough_to_go_on() {
        let of = |v: &[(u8, Pace)]| bar(v.iter().copied());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[(100, Pace::Failed), (3, Pace::Going)]), Some(Bar::Going(3)));
        assert_eq!(of(&[(100, Pace::Going), (30, Pace::Paused)]), Some(Bar::Paused));
        assert_eq!(of(&[(100, Pace::Going), (30, Pace::Failed)]), Some(Bar::Failed));
    }
    #[test]
    fn another_game_is_another_one() {
        let game = |id: &str| Shelved { id: id.into(), ..Default::default() };
        let mut s = Shelf::of(vec![game("a"), game("b"), game("c")]);
        let mut last = String::new();
        for i in 0..30 {
            s.turn(1_800_000_000, i * 7919);
            let now = s.game().unwrap().id.clone();
            assert_ne!(now, last);
            last = now;
        }
    }
}
