//! Snowball, who lives next to the limits: how it feels and what it does. How that looks is up to the shell.

/// How much is left, as somebody feels it who lives on it. The steps are those of the colours of the rings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feel {
    #[default]
    Calm,
    Uneasy,
    Scared,
    /// Nothing is left.
    Spent,
}
impl Feel {
    /// `used`: per cent of the limit that is closest to its end.
    pub fn of(used: f32) -> Feel {
        match used {
            u if u >= 99.5 => Feel::Spent,
            u if u > 92.0 => Feel::Scared,
            u if u > 80.0 => Feel::Uneasy,
            _ => Feel::Calm,
        }
    }
}

/// What goes on around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    /// Per cent of the limit that is closest to its end.
    pub used: f32,
    /// An agent is at work.
    pub works: bool,
    pub music: bool,
    /// Nobody is at the computer.
    pub away: bool,
    /// Something good has just happened.
    pub cheer: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mood {
    pub feel: Feel,
    pub works: bool,
    pub music: bool,
    pub asleep: bool,
    pub cheer: bool,
}
/// A small movement that is over by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Blink,
    Glance,
    Type,
    /// Looks around with a drop of sweat.
    Fret,
    Shiver,
    Sigh,
    Cheer,
}
impl Mood {
    pub fn new(a: Around) -> Mood {
        let feel = Feel::of(a.used);
        // Who has nothing left neither works nor listens.
        let able = feel != Feel::Spent;
        let (works, music) = (a.works && able, a.music && able);
        Mood { feel, works, music, asleep: a.away && !works && !music, cheer: a.cheer && feel <= Feel::Uneasy && !a.away }
    }
    /// Whether it moves to the music. Who is scared only hears it.
    pub fn dances(&self) -> bool {
        self.music && self.feel <= Feel::Uneasy
    }
    /// What it does as the `n`th thing in this mood, and after how many milliseconds something else. Nothing while it sleeps.
    pub fn next(&self, n: u32) -> Option<(Gesture, u64)> {
        // Not like a clock.
        let rest = [3800, 5200, 2900, 6100, 4500][n as usize % 5];
        Some(match self.feel {
            _ if self.asleep => return None,
            _ if self.cheer => (Gesture::Cheer, 2000),
            Feel::Spent => (Gesture::Sigh, rest + 1500),
            Feel::Scared => (Gesture::Shiver, rest / 2),
            Feel::Uneasy if n.is_multiple_of(2) => (Gesture::Fret, 3200),
            _ if self.works => (Gesture::Type, if n % 4 == 3 { 2600 } else { 1300 }),
            _ if n % 4 == 3 => (Gesture::Glance, rest),
            _ => (Gesture::Blink, rest),
        })
    }
    /// In words, for a tip. What matters most comes first. `own`: it is not Snowball.
    pub fn says(&self, own: bool) -> &'static str {
        if own {
            return match self.feel {
                Feel::Spent => "Your pet has run out of limits",
                _ if self.asleep => "Your pet is asleep",
                Feel::Scared => "Your pet is scared: hardly anything is left",
                Feel::Uneasy => "Your pet is nervous: little is left",
                _ if self.works => "Your pet is working along",
                _ if self.music => "Your pet is listening to the music",
                _ => "Your pet is fine",
            };
        }
        match self.feel {
            Feel::Spent => "Snowball has run out of limits",
            _ if self.asleep => "Snowball is asleep",
            Feel::Scared => "Snowball is scared: hardly anything is left",
            Feel::Uneasy => "Snowball is nervous: little is left",
            _ if self.works => "Snowball is working along",
            _ if self.music => "Snowball is listening to the music",
            _ => "Snowball is fine",
        }
    }
}

/// How it moves to the music: up with the bass, and over to the other side on every beat.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sway {
    /// What the bass has been like lately.
    lately: f32,
    left: bool,
    /// How many steps ago it changed sides.
    since: u32,
}
impl Sway {
    /// With the loudness of the bands from low to high, some 30 times a second: how high it is, 0–1, and how far to a side, -1–1.
    pub fn step(&mut self, v: &[f32; 5]) -> (f32, f32) {
        let bass = v[0].max(v[1] * 0.8).clamp(0.0, 1.0);
        self.since += 1;
        // Nobody can sway faster than five times a second.
        if bass > self.lately + 0.2 && self.since >= 6 {
            (self.left, self.since) = (!self.left, 0);
        }
        self.lately += (bass - self.lately) * if bass < self.lately { 0.5 } else { 0.25 };
        let far = (bass * 1.3).min(1.0);
        (bass, if self.left { -far } else { far })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mood(used: f32) -> Mood {
        Mood::new(Around { used, ..Default::default() })
    }
    #[test]
    fn feels_what_the_rings_show() {
        let all = [0.0, 80.0, 81.0, 92.0, 93.0, 99.4, 99.6, 100.0].map(|u| mood(u).feel);
        use Feel::*;
        assert_eq!(all, [Calm, Calm, Uneasy, Uneasy, Scared, Scared, Spent, Spent]);
    }
    #[test]
    fn sleeps_only_when_nothing_goes_on() {
        let away = Around { away: true, ..Default::default() };
        assert!(Mood::new(away).asleep && Mood::new(away).next(0).is_none());
        assert!(!Mood::new(Around { works: true, ..away }).asleep && !Mood::new(Around { music: true, ..away }).asleep);
        assert!(!mood(0.0).asleep);
    }
    #[test]
    fn fear_is_stronger_than_music_and_joy() {
        let at = |used| Mood::new(Around { used, works: true, music: true, cheer: true, away: false });
        assert!(at(50.0).dances() && at(85.0).dances() && !at(95.0).dances() && !at(100.0).dances());
        assert_eq!(at(50.0).next(0).unwrap().0, Gesture::Cheer);
        assert_eq!((at(95.0).next(0).unwrap().0, at(100.0).next(0).unwrap().0), (Gesture::Shiver, Gesture::Sigh));
        assert!(at(95.0).works && !at(100.0).works, "nothing is left to work with");
    }
    #[test]
    fn is_never_busy_all_the_time() {
        for m in [mood(0.0), mood(85.0), mood(95.0), mood(100.0), Mood { works: true, ..Default::default() }] {
            assert!((0..20).all(|n| m.next(n).unwrap().1 >= 1300), "{m:?}");
        }
        // Also in its work it looks up now and then, and somebody nervous still blinks.
        let of = |m: Mood| (0..8).map(|n| m.next(n).unwrap().0).collect::<Vec<_>>();
        assert!(of(mood(0.0)).contains(&Gesture::Glance) && of(mood(85.0)).contains(&Gesture::Blink));
    }
    #[test]
    fn sways_with_the_beat() {
        let (mut s, mut sides, mut last) = (Sway::default(), 0, 0.0f32);
        // Two beats a second for five seconds.
        for i in 0..150 {
            let bass = if i % 15 < 3 { 0.9 } else { 0.1 };
            let (up, side) = s.step(&[bass, 0.0, 0.0, 0.0, 0.0]);
            assert!((0.0..=1.0).contains(&up) && (-1.0..=1.0).contains(&side));
            sides += (side * last < 0.0) as u32;
            last = side;
        }
        assert!((9..=10).contains(&sides), "{sides}");
        assert_eq!(s.step(&[0.0; 5]), (0.0, if s.left { -0.0 } else { 0.0 }));
        // A steady hum is no beat.
        let mut s = Sway::default();
        let sides: Vec<bool> = (0..60).map(|_| s.step(&[0.5; 5]).1 > 0.0).skip(10).collect();
        assert!(sides.iter().all(|x| *x == sides[0]));
    }
}
