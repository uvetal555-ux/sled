//! What a week was like: how long the computer was in use and for what, and what was listened to.
use crate::date::Date;
use crate::store::ScreenTime;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// As long as the times of the apps are kept.
const DAYS: i64 = 60;
/// Shorter than that a song was only skipped.
const LISTENED: f64 = 30.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub secs: i64,
    pub plays: u32,
}

/// What was listened to, and which week has been told about.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heard {
    pub days: BTreeMap<String, Vec<Song>>,
    /// The first day of the week in which there was a word about the last one.
    pub told: String,
}
impl Heard {
    pub fn add(&mut self, day: Date, title: &str, artist: &str, secs: i64, plays: u32) {
        let list = self.days.entry(day.key()).or_default();
        match list.iter_mut().find(|s| s.title == title && s.artist == artist) {
            Some(s) => (s.secs, s.plays) = (s.secs + secs, s.plays + plays),
            None => list.push(Song { title: title.into(), artist: artist.into(), secs, plays }),
        }
        let oldest = day.add(-DAYS).key();
        self.days.retain(|k, _| *k >= oldest);
    }
    /// The week that is over and has not been told about, by its first day.
    pub fn due(&self, screen: &ScreenTime, today: Date, monday: bool) -> Option<Date> {
        let this = today.week_start(monday);
        let last = this.add(-7);
        // The week may begin on another day since then.
        let told = (-1..7).any(|i| self.told == this.add(i).key());
        (!told && Recap::new(screen, self, last).total > 0).then_some(last)
    }
}

/// Counts how often a song was played. One that goes round and round is played once each time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plays {
    heard: f64,
    plays: u32,
}
impl Plays {
    /// So many more seconds of a song of this length. How many plays that adds.
    pub fn more(&mut self, secs: f64, length: f64) -> u32 {
        self.heard += secs;
        let first = LISTENED.min(length / 2.0);
        let all = if self.heard < first { 0 } else { 1 + ((self.heard - first) / length.max(1.0)) as u32 };
        let new = all.saturating_sub(self.plays);
        self.plays += new;
        new
    }
}

/// One week.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recap {
    pub first: Date,
    pub days: [i64; 7],
    pub total: i64,
    /// The week before, if all of it is known.
    pub before: Option<i64>,
    pub apps: Vec<(String, i64)>,
    pub songs: Vec<Song>,
    /// Seconds of music.
    pub music: i64,
    /// Who was listened to the longest, and for how long.
    pub singer: Option<(String, i64)>,
}
impl Recap {
    pub fn new(screen: &ScreenTime, heard: &Heard, first: Date) -> Recap {
        let sum = |from: Date| (0..7).map(|i| screen.total(from.add(i))).sum::<i64>();
        let mut apps = BTreeMap::<&str, i64>::new();
        let mut songs = BTreeMap::<(&str, &str), Song>::new();
        let mut singers = BTreeMap::<&str, i64>::new();
        for day in (0..7).map(|i| first.add(i).key()) {
            for (a, s) in screen.days.get(&day).into_iter().flatten() {
                *apps.entry(a).or_default() += s;
            }
            for s in heard.days.get(&day).into_iter().flatten() {
                let all = songs.entry((&s.title, &s.artist)).or_insert_with(|| Song { secs: 0, plays: 0, ..s.clone() });
                (all.secs, all.plays) = (all.secs + s.secs, all.plays + s.plays);
                if !s.artist.is_empty() {
                    *singers.entry(&s.artist).or_default() += s.secs;
                }
            }
        }
        let mut apps: Vec<_> = apps.into_iter().map(|(a, s)| (a.to_string(), s)).collect();
        apps.sort_by_key(|a| std::cmp::Reverse(a.1));
        let music = songs.values().map(|s| s.secs).sum();
        let mut songs: Vec<_> = songs.into_values().filter(|s| s.plays > 0).collect();
        songs.sort_by_key(|s| std::cmp::Reverse((s.plays, s.secs)));
        // Of the oldest week there may be only the end.
        let whole = screen.days.keys().next().is_some_and(|d| *d <= first.add(-7).key());
        Recap {
            first,
            days: std::array::from_fn(|i| screen.total(first.add(i as i64))),
            total: sum(first),
            before: Some(sum(first.add(-7))).filter(|b| whole && *b > 0),
            apps,
            songs,
            music,
            singer: singers.into_iter().max_by_key(|s| s.1).map(|(a, s)| (a.to_string(), s)),
        }
    }
    /// Which day was the longest: 0 is the first one.
    pub fn longest(&self) -> Option<usize> {
        (0..7).max_by_key(|i| (self.days[*i], std::cmp::Reverse(*i))).filter(|i| self.days[*i] > 0)
    }
    pub fn is_empty(&self) -> bool {
        self.total == 0 && self.music == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MONDAY: Date = Date { y: 2026, m: 12, d: 14 };

    #[test]
    fn a_week_adds_up() {
        let (mut screen, mut heard) = (ScreenTime::default(), Heard::default());
        screen.add(MONDAY.add(-1), "Edge", 100);
        screen.add(MONDAY, "Edge", 3600);
        screen.add(MONDAY.add(2), "Notes", 5000);
        screen.add(MONDAY.add(6), "Edge", 2000);
        screen.add(MONDAY.add(7), "Edge", 9999);
        heard.add(MONDAY, "Lanterns", "Ada", 200, 1);
        heard.add(MONDAY.add(1), "Lanterns", "Ada", 210, 1);
        heard.add(MONDAY.add(1), "Harbour", "Grace", 600, 1);
        heard.add(MONDAY.add(1), "Skipped", "Joan", 5, 0);
        let r = Recap::new(&screen, &heard, MONDAY);
        assert_eq!((r.total, r.before, r.longest()), (10_600, None, Some(2)));
        screen.add(MONDAY.add(-7), "Edge", 50);
        assert_eq!(Recap::new(&screen, &heard, MONDAY).before, Some(150));
        assert_eq!(r.apps, [("Edge".to_string(), 5600), ("Notes".to_string(), 5000)]);
        assert_eq!(r.songs.iter().map(|s| (s.title.as_str(), s.plays, s.secs)).collect::<Vec<_>>(), [("Lanterns", 2, 410), ("Harbour", 1, 600)]);
        assert_eq!((r.music, r.singer), (1015, Some(("Grace".into(), 600))));
        let empty = Recap::new(&screen, &heard, MONDAY.add(-70));
        assert!(empty.is_empty() && empty.longest().is_none() && empty.before.is_none());
    }
    #[test]
    fn told_once_a_week() {
        let mut screen = ScreenTime::default();
        let mut heard = Heard::default();
        assert_eq!(heard.due(&screen, MONDAY.add(7), true), None);
        screen.add(MONDAY.add(3), "Edge", 60);
        assert_eq!(heard.due(&screen, MONDAY.add(5), true), None);
        assert_eq!(heard.due(&screen, MONDAY.add(9), true), Some(MONDAY));
        heard.told = MONDAY.add(7).key();
        assert_eq!(heard.due(&screen, MONDAY.add(10), true), None);
        assert_eq!(heard.due(&screen, MONDAY.add(14), true), None);
        // The week begins on Sunday from now on, or no longer does.
        screen.add(MONDAY.add(-1), "Edge", 60);
        assert_eq!(heard.due(&screen, MONDAY.add(10), false), None);
        heard.told = MONDAY.add(6).key();
        assert_eq!(heard.due(&screen, MONDAY.add(10), true), None);
    }
    #[test]
    fn a_play_is_more_than_a_moment() {
        let mut t = Plays::default();
        assert_eq!((t.more(20.0, 200.0), t.more(15.0, 200.0), t.more(100.0, 200.0)), (0, 1, 0));
        // It goes round.
        assert_eq!((t.more(100.0, 200.0), t.more(200.0, 200.0)), (1, 1));
        assert_eq!(Plays::default().more(16.0, 30.0), 1);
    }
    #[test]
    fn old_days_go() {
        let mut h = Heard::default();
        h.add(MONDAY.add(-100), "Old", "", 5, 1);
        h.add(MONDAY, "New", "", 5, 1);
        assert_eq!(h.days.len(), 1);
    }
}
