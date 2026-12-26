//! What Sled adds to the texts of the program it is a fork of. Kept apart from `lang/`, so that a new
//! version of Smooth can be merged without touching any of this.
//!
//! The files in `ours/` hold `English = translation` lines like those in `lang/`, without the `@` ones.
use crate::date::Date;
use crate::i18n::{duration_units, language_code, long_date, span, weekday};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

type Texts = HashMap<&'static str, &'static str>;
const FILES: [(&str, &str); 2] = [("ru", include_str!("ours/ru.txt")), ("pl", include_str!("ours/pl.txt"))];

fn texts(code: &str) -> Option<&'static Texts> {
    static ALL: [OnceLock<Texts>; FILES.len()] = [const { OnceLock::new() }; FILES.len()];
    let i = FILES.iter().position(|f| f.0 == code)?;
    Some(ALL[i].get_or_init(|| FILES[i].1.lines().filter_map(|l| l.split_once(" = ")).collect()))
}
/// A text only we have, in the language in use. The forms of a number are under `one|many`.
pub fn text(en: &str) -> Option<&'static str> {
    texts(language_code())?.get(en).copied()
}
/// Whether each of our languages has it.
pub fn known(en: &str) -> bool {
    FILES.iter().all(|f| texts(f.0).is_some_and(|t| t.contains_key(en)))
}
/// Our name instead of that of Smooth, which its texts mention.
pub fn named(s: &'static str) -> &'static str {
    if !s.contains(crate::ORIGIN) {
        return s;
    }
    static DONE: Mutex<Option<Texts>> = Mutex::new(None);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    done.get_or_insert_default().entry(s).or_insert_with(|| s.replace(crate::ORIGIN, crate::APP).leak())
}

/// `4h 13m`, and longer times in hours however many there are: `36h 12m`.
pub fn hours(secs: i64) -> String {
    match (secs.max(0) + 30) / 60 {
        0..1440 => span(secs),
        m => duration_units(format!("{}h {}m", m / 60, m % 60)),
    }
}
/// `December 24` / `24 декабря`.
fn day(d: Date) -> String {
    long_date(d).replacen(weekday(d.weekday()), "", 1).trim_matches([' ', ',', '.']).into()
}
/// From one day to another: `May 11–17`, `28 апреля – 4 мая`.
pub fn dates(a: Date, b: Date) -> String {
    match (a.m == b.m, language_code()) {
        _ if a == b => day(a),
        (true, "ru" | "pl") => format!("{}–{}", a.d, day(b)),
        (true, "en") => format!("{}–{}", day(a), b.d),
        _ => format!("{} – {}", day(a), day(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn our_files_are_whole() {
        let keys = |i: usize| {
            let mut keys = std::collections::BTreeSet::new();
            for line in FILES[i].1.lines() {
                let (key, value) = line.split_once(" = ").expect(line);
                assert!(keys.insert(key), "twice: {key}");
                assert!(!value.trim().is_empty(), "empty: {key}");
                if key.contains('|') {
                    assert_eq!(value.split('|').count(), 3, "{key}");
                } else {
                    assert_eq!(key.matches("{}").count(), value.matches("{}").count(), "{key}");
                }
            }
            keys
        };
        assert_eq!(keys(0), keys(1));
        assert!(known("Your week") && !known("Settings"));
    }
    #[test]
    fn texts_name_the_fork() {
        assert_eq!(named("Update Smooth"), "Update Sled");
        assert_eq!(named("Update"), "Update");
    }
}
