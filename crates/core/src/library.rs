//! What to play: the games of Steam that are installed and have been left alone for a while.
use crate::i18n::{duration_units, plural, tr};
use std::collections::HashMap;

/// A game on this computer that could be played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelved {
    /// The id its button on the bar has.
    pub id: String,
    pub name: String,
    /// When it was last played, in seconds since 1970. `None`: never, or nobody knows.
    pub last: Option<i64>,
    pub minutes: u32,
    /// A wide picture of it.
    pub cover: Option<String>,
}

const DAY: i64 = 86400;
/// Whoever played it since then has not forgotten it.
const FRESH: i64 = 21 * DAY;
/// Steam did not exist before. An earlier date stands for something else.
const STEAM_BEGAN: i64 = 1_063_324_800;

pub fn moment(at: i64) -> Option<i64> {
    (at >= STEAM_BEGAN).then_some(at)
}

enum Token {
    Text(String),
    Open,
    Close,
}
fn tokens(text: &str) -> Vec<Token> {
    let mut out = vec![];
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = rest.next() {
                    match c {
                        '"' => break,
                        '\\' => s.extend(rest.next()),
                        c => s.push(c),
                    }
                }
                out.push(Token::Text(s));
            }
            _ => {}
        }
    }
    out
}

/// When each game was last played and for how many minutes in all, from the `localconfig.vdf` of an account.
pub fn played(text: &str) -> HashMap<String, (Option<i64>, u32)> {
    const APPS: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
    let mut out: HashMap<String, (Option<i64>, u32)> = HashMap::new();
    let mut path: Vec<String> = vec![];
    let mut key: Option<String> = None;
    for t in tokens(text) {
        match t {
            Token::Open => path.push(key.take().unwrap_or_default()),
            Token::Close => {
                path.pop();
                key = None;
            }
            Token::Text(s) => match key.take() {
                None => key = Some(s),
                Some(k) => {
                    let [above @ .., app] = &path[..] else { continue };
                    if above.len() != APPS.len() || !above.iter().zip(APPS).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
                        continue;
                    }
                    if k.eq_ignore_ascii_case("LastPlayed") {
                        out.entry(app.clone()).or_default().0 = s.parse().ok().and_then(moment);
                    } else if k.eq_ignore_ascii_case("Playtime") {
                        out.entry(app.clone()).or_default().1 = s.parse().unwrap_or(0);
                    }
                }
            },
        }
    }
    out
}

/// The account that signed in last, by the number its folder has, from `loginusers.vdf`.
pub fn account(text: &str) -> Option<u32> {
    let mut path: Vec<String> = vec![];
    let mut key: Option<String> = None;
    let mut all: Vec<(bool, i64, u32)> = vec![];
    for t in tokens(text) {
        match t {
            Token::Open => {
                path.push(key.take().unwrap_or_default());
                if let [_, id] = &path[..] {
                    // The lower half of the long number.
                    all.extend(id.parse::<u64>().ok().map(|n| (false, 0, n as u32)));
                }
            }
            Token::Close => {
                path.pop();
                key = None;
            }
            Token::Text(s) => match key.take() {
                None => key = Some(s),
                Some(k) => {
                    if let Some(a) = all.last_mut().filter(|_| path.len() == 2) {
                        match k.to_lowercase().as_str() {
                            "mostrecent" => a.0 = s == "1",
                            "timestamp" => a.1 = s.parse().unwrap_or(0),
                            _ => {}
                        }
                    }
                }
            },
        }
    }
    all.into_iter().max().map(|a| a.2)
}

/// How much it deserves another look: the longer ago the better, and better still if it was liked once.
fn weight(g: &Shelved, now: i64) -> u64 {
    let days = g.last.map_or(180, |t| ((now - t) / DAY).clamp(1, 720)) as u64;
    days + g.minutes.min(3000) as u64 / 5
}
/// Another game than those in `seen`; once all have been, it starts over, but never with the one just shown. `dice` is
/// any number.
pub fn pick(all: &[Shelved], seen: &[String], now: i64, dice: u64) -> Option<usize> {
    let old = |g: &Shelved| g.last.is_none_or(|t| now - t >= FRESH);
    let some = |f: &dyn Fn(&Shelved) -> bool| (0..all.len()).filter(|i| f(&all[*i])).collect::<Vec<_>>();
    let new = |g: &Shelved| !seen.contains(&g.id);
    let mut from = some(&|g| old(g) && new(g));
    if from.is_empty() {
        // Nothing is forgotten here at all, or everything that is has been shown.
        let any = all.iter().any(old);
        from = some(&|g| (old(g) || !any) && (new(g) || !any && seen.last() != Some(&g.id)));
    }
    if from.is_empty() {
        from = some(&|g| old(g) && seen.last() != Some(&g.id));
    }
    if from.is_empty() {
        from = (0..all.len()).collect();
    }
    let total: u64 = from.iter().map(|i| weight(&all[*i], now)).sum();
    let mut left = dice % total.max(1);
    from.iter().copied().find(|i| {
        let w = weight(&all[*i], now);
        let hit = left < w;
        left = left.saturating_sub(w);
        hit
    })
}

/// `Not opened for 4 months · 12h played`
pub fn story(g: &Shelved, now: i64) -> String {
    let last = match g.last.map(|t| (now - t).max(0) / DAY) {
        None if g.minutes == 0 => tr("Never opened yet").to_string(),
        None => tr("Not opened for a long time").into(),
        Some(0) => tr("Played today").into(),
        Some(d) => {
            let ago = match d {
                ..60 => plural(d as u64, "day", "days"),
                60..730 => plural(d as u64 * 12 / 365, "month", "months"),
                _ => plural(d as u64 / 365, "year", "years"),
            };
            tr("Not opened for {}").replace("{}", &ago)
        }
    };
    let time = match g.minutes {
        0 => return last,
        m @ ..60 => duration_units(format!("{m}m")),
        m => duration_units(format!("{}h", (m + 30) / 60)),
    };
    format!("{last} · {}", tr("{} played").replace("{}", &time))
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000;
    fn game(id: &str, days: Option<i64>, minutes: u32) -> Shelved {
        Shelved { id: id.into(), name: id.into(), last: days.map(|d| NOW - d * DAY), minutes, cover: None }
    }

    #[test]
    fn times_belong_to_the_game_they_stand_in() {
        let t = r#""UserLocalConfigStore" { "streaming" { "LastPlayed" "1" }
            "Software" { "valve" { "Steam" { "SomeName" "a \"quoted\" {brace"
              "apps" { "10" { "LastPlayed" "1700000000" "Playtime" "90" "cloud" { "Playtime" "7" } }
                       "20" { "LastPlayed" "86400" "Playtime" "5" } "30" { "Playtime" "x" } } } } }
            "apps" { "40" { "LastPlayed" "1700000000" } } }"#;
        let p = played(t);
        assert_eq!(p.get("10"), Some(&(Some(1_700_000_000), 90)));
        assert_eq!(p.get("20"), Some(&(None, 5)), "1970 is no date");
        assert_eq!(p.get("30"), Some(&(None, 0)));
        assert_eq!(p.len(), 3);
        for cut in 0..t.len() {
            played(t.get(..cut).unwrap_or(""));
        }
    }
    #[test]
    fn the_account_used_last_counts() {
        let t = r#""users" { "76561197960265729" { "MostRecent" "0" "Timestamp" "9" } "76561197960265730" { "mostrecent" "1" "Timestamp" "5" } }"#;
        assert_eq!(account(t), Some(2));
        assert_eq!(account(&t.replace(r#""mostrecent" "1""#, "")), Some(1), "then the later one");
        assert_eq!(account(""), None);
    }
    #[test]
    fn every_forgotten_game_has_its_turn_before_one_comes_back() {
        let all = [game("a", Some(400), 600), game("b", None, 0), game("c", Some(2), 9000), game("d", Some(50), 5)];
        for start in 0..50 {
            let mut seen = vec![];
            for turn in 0..3 {
                let g = &all[pick(&all, &seen, NOW, start * 7919 + turn * 104_729).unwrap()];
                assert!(g.id != "c" && !seen.contains(&g.id));
                seen.push(g.id.clone());
            }
            let again = &all[pick(&all, &seen, NOW, start).unwrap()].id;
            assert!(again != "c" && seen.last() != Some(again));
        }
    }
    #[test]
    fn there_is_an_answer_even_if_nothing_is_forgotten() {
        let all = [game("a", Some(1), 5), game("b", Some(3), 5)];
        let first = pick(&all, &[], NOW, 3).unwrap();
        let seen = vec![all[first].id.clone()];
        assert_ne!(pick(&all, &seen, NOW, 3), Some(first));
        assert_eq!(pick(&all[..1], &["a".into()], NOW, 3), Some(0));
        assert_eq!(pick(&[], &[], NOW, 3), None);
    }
}
