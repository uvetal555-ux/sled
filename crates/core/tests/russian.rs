//! The language is one for the whole program, so all of this is one test in a file of its own.
use smooth_core::date::Date;
use smooth_core::i18n::*;
use smooth_core::ours::{dates, hours};

#[test]
fn our_texts_in_every_language() {
    let week = |m, d| dates(Date::new(2026, m, d), Date::new(2026, m, d).add(6));
    let plays = |n| plural(n, "play", "plays");
    let today = Date::new(2026, 5, 14);
    let ago = |n: i64| smooth_core::offers::day(today.add(-n).at(600), today);

    set_language("ru");
    assert_eq!((tr("Night light"), tr("Your week")), ("Ночной свет", "Итоги недели"));
    assert_eq!(tr("Update Smooth"), "Обновить Sled");
    assert_eq!(smooth_core::calc::eval("25% от 200", true, false), Some(50.0));
    assert!(smooth_core::search::score("учетная", "Учётная запись").is_some());
    assert_eq!((week(12, 14), week(4, 27)), ("14–20 декабря".into(), "27 апреля – 3 мая".into()));
    assert_eq!(dates(Date::new(2026, 5, 3), Date::new(2026, 5, 3)), "3 мая");
    assert_eq!([1, 2, 5, 11, 21].map(plays), ["1 раз", "2 раза", "5 раз", "11 раз", "21 раз"]);
    assert_eq!((hours(130_320), hours(5400)), ("36ч 12м".into(), "1ч 30м".into()));
    assert_eq!([ago(1), ago(3), ago(20), ago(400)], ["Вчера", "Понедельник", "24 апреля", "Апрель 2025"]);

    let played = |days: i64, minutes| smooth_core::library::story(&smooth_core::library::Shelved { last: Some(2_000_000_000 - days * 86400), minutes, ..Default::default() }, 2_000_000_000);
    assert_eq!((played(125, 730), played(40, 0), played(800, 20)), ("Не запускалась 4 месяца · наиграно 12ч".into(), "Не запускалась 40 дней".into(), "Не запускалась 2 года · наиграно 20м".into()));

    set_language("pl");
    assert_eq!((week(12, 14), week(4, 27)), ("14–20 grudnia".into(), "27 kwietnia – 3 maja".into()));
    assert_eq!([1, 2, 5].map(plays), ["1 raz", "2 razy", "5 razy"]);

    set_language("en");
    assert_eq!((tr("Your week"), tr("Update Smooth")), ("Your week", "Update Sled"));
    assert_eq!((played(125, 730), played(900, 20)), ("Not opened for 4 months · 12h played".into(), "Not opened for 2 years · 20m played".into()));
    let never = smooth_core::library::Shelved::default();
    assert_eq!((smooth_core::library::story(&never, 2_000_000_000), played(0, 0)), ("Never opened yet".into(), "Played today".into()));
    assert_eq!((week(12, 14), week(4, 27)), ("December 14–20".into(), "April 27 – May 3".into()));
    assert_eq!([1, 2].map(plays), ["1 play", "2 plays"]);
    assert_eq!((hours(130_320), hours(90)), ("36h 12m".into(), "2m".into()));
    assert_eq!([ago(0), ago(1), ago(3), ago(20), ago(400)], ["Today", "Yesterday", "Monday", "April 24", "April 2025"]);

    // Those we have no texts for show ours in English, with everything around them in their own words.
    set_language("de");
    assert_eq!((tr("Your week"), week(12, 14)), ("Your week", "14. Dezember – 20. Dezember".into()));
    set_language("hu");
    assert_eq!(dates(Date::new(2026, 12, 24), Date::new(2026, 12, 24)), "december 24");
}
