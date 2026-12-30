//! What can be done with a text that was just copied: a price in one's own money, an address on a map, a translation.
//! Only what is unmistakable. A pill that speaks up over every other text would soon be switched off.
use crate::calc;
use crate::i18n::{language_code, locales};
use crate::secrets::looks_secret;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Grasp {
    /// How much, and the code of the currency.
    Price(f64, &'static str),
    /// The address of a map with it.
    Place(String),
    Foreign,
}

/// Code, the sign to show, and what else it is called.
const MONEY: [(&str, &str, &[&str]); 21] = [
    ("USD", "$", &["$", "us$"]),
    ("EUR", "€", &["€"]),
    ("RUB", "₽", &["₽", "руб", "руб.", "рублей", "рубля", "рубль"]),
    ("GBP", "£", &["£"]),
    ("UAH", "₴", &["₴", "грн", "грн."]),
    ("KZT", "₸", &["₸", "тг", "тенге"]),
    ("BYN", "Br", &[]),
    ("PLN", "zł", &["zł"]),
    ("CZK", "Kč", &["kč"]),
    ("TRY", "₺", &["₺"]),
    ("GEL", "₾", &["₾"]),
    ("AMD", "֏", &["֏"]),
    ("ILS", "₪", &["₪"]),
    ("INR", "₹", &["₹"]),
    ("JPY", "¥", &["¥"]),
    ("CNY", "CN¥", &["cn¥", "元"]),
    ("KRW", "₩", &["₩"]),
    ("CHF", "CHF", &[]),
    ("CAD", "CA$", &["ca$", "c$"]),
    ("AUD", "A$", &["a$", "au$"]),
    ("BRL", "R$", &["r$"]),
];
/// Those to choose from as one's own.
pub fn currencies() -> impl Iterator<Item = &'static str> {
    MONEY.iter().map(|m| m.0)
}
fn currency(word: &str) -> Option<&'static str> {
    let w = word.trim();
    // In small letters a code can be a word.
    let sign = w.to_lowercase();
    MONEY.iter().find(|m| m.0 == w || m.2.contains(&sign.as_str())).map(|m| m.0)
}
/// Codes that mean something else in front of a number, such as a processor.
const NAMES: [&str; 2] = ["AMD", "TRY"];

/// `1 299,99`, `1,299.99`, `1.299`, `0.5`. `points`: whether a point can part thousands in that money.
fn number(s: &str, points: bool) -> Option<f64> {
    let s: String = s.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’')).collect();
    if !s.starts_with(|c: char| c.is_ascii_digit()) || !s.ends_with(|c: char| c.is_ascii_digit()) || !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) {
        return None;
    }
    let last = s.rfind(['.', ',']);
    let Some(at) = last else { return s.parse().ok() };
    let (whole, part) = (&s[..at], &s[at + 1..]);
    let sign = s[at..].chars().next()?;
    // Three digits behind the only kind of sign there is are thousands, unless there is nothing before them.
    let thousands = part.len() == 3 && (points || sign == ',') && whole != "0" && !whole.contains(if sign == '.' { ',' } else { '.' });
    let (whole, part) = if thousands { (s.as_str(), "") } else { (whole, part) };
    let groups: Vec<&str> = whole.split(['.', ',']).collect();
    if groups.len() > 1 && (groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3)) || !thousands && whole.contains(sign) || part.len() > 4 {
        return None;
    }
    format!("{}.{part}0", groups.concat()).parse().ok()
}
/// The whole text is a price, and not a sentence with one in it.
fn price(text: &str) -> Option<(f64, &'static str)> {
    let mut t = text.trim();
    if t.chars().count() > 26 || t.contains('\n') {
        return None;
    }
    // A month, a piece, a kilogram.
    if let Some((before, per)) = t.split_once('/') {
        if per.trim().is_empty() || per.chars().count() > 8 || !per.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '.')) {
            return None;
        }
        t = before.trim();
    }
    let digit = |c: char| c.is_ascii_digit();
    let (from, to) = (t.find(digit)?, t.rfind(digit)? + 1);
    let (before, mut after) = (t[..from].trim(), t[to..].trim());
    let mut times = 1.0;
    // `$49k`, `$1.2M`
    if let Some(rest) = after.strip_prefix(['k', 'K', 'M']).filter(|r| !r.starts_with(char::is_alphabetic) && !before.is_empty()) {
        times = if after.starts_with('M') { 1e6 } else { 1e3 };
        after = rest.trim();
    }
    let of = match (currency(before), currency(after)) {
        (Some(a), None) if after.is_empty() && !NAMES.contains(&before) => a,
        (None, Some(b)) if before.is_empty() => b,
        // `$49 USD`
        (Some(a), Some(b)) if a == b || before == "$" && matches!(b, "CAD" | "AUD") => b,
        _ => return None,
    };
    // `$1.125` is a little more than a dollar, `1.299 €` a lot more than one euro. Nobody writes `$1.125k` for a million.
    let points = times == 1.0 && !matches!(of, "USD" | "GBP" | "CAD" | "AUD" | "JPY" | "CNY" | "INR" | "KRW" | "ILS");
    let v = number(&t[from..to], points)? * times;
    (v > 0.0 && v < 1e12).then_some((v, of))
}

/// What a text is good for. `own`: the currency to have prices in.
pub fn grasp(text: &str, own: &str, language: &str) -> Option<Grasp> {
    if let Some((v, of)) = price(text) {
        return (of != own).then_some(Grasp::Price(v, of));
    }
    if looks_secret(text) {
        return None;
    }
    place(text).map(Grasp::Place).or_else(|| foreign(text, language).then_some(Grasp::Foreign))
}

fn capital(w: &str) -> bool {
    w.starts_with(char::is_uppercase)
}
fn house(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().count() <= 6 && w.chars().filter(|c| c.is_alphabetic()).count() <= 2 && !w.contains(['.', ':', '%'])
}
/// A street and a number, and not much else.
fn place(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !(8..=120).contains(&line.chars().count()) || line.contains(['@', '=', '{', '<', '?', '!', ';', '\\']) || line.contains("://") {
        return None;
    }
    let apart = line.replace(',', " ").replace('.', ". ");
    let words: Vec<&str> = apart.split_whitespace().filter(|w| *w != ".").collect();
    if words.len() > 16 {
        return None;
    }
    let bare = |w: &str| w.trim_end_matches('.').to_lowercase();
    let near = |i: usize| [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|i| words.get(i)).any(|w| capital(w) && w.chars().count() > 2);
    // The number may come after the street, or after the name when that comes later.
    let behind = |i: usize| words.iter().skip(i + 1).take(5).any(|w| house(w));
    const RUSSIAN: [&str; 16] = ["ул", "улица", "проспект", "просп", "пр-т", "пр-кт", "переулок", "пер", "шоссе", "бульвар", "б-р", "набережная", "наб", "проезд", "тракт", "аллея"];
    let russian = words.iter().enumerate().any(|(i, w)| RUSSIAN.contains(&bare(w).as_str()) && near(i) && behind(i));
    // Yandex, which knows the others better, does not open there.
    const UKRAINIAN: [&str; 2] = ["вул", "вулиця"];
    let ukrainian = words.iter().enumerate().any(|(i, w)| UKRAINIAN.contains(&bare(w).as_str()) && near(i) && behind(i));
    const ENGLISH: [&str; 17] = ["street", "st", "avenue", "ave", "road", "rd", "boulevard", "blvd", "lane", "ln", "drive", "dr", "way", "square", "court", "ct", "terrace"];
    let english = words.iter().enumerate().any(|(i, w)| {
        // `221B Baker Street`
        capital(w) && ENGLISH.contains(&bare(w).as_str()) && (1..=4).any(|n| i > n && house(words[i - n - 1]) && words[i - n..i].iter().all(|w| capital(w)))
    });
    let german = words.windows(2).any(|w| capital(w[0]) && ["straße", "strasse", "str"].iter().any(|s| bare(w[0]).ends_with(s) && bare(w[0]).len() > s.len() + 2) && house(w[1]));
    let polish = words.windows(3).any(|w| matches!(bare(w[0]).as_str(), "ul" | "al") && capital(w[1])) && words.iter().any(|w| house(w));
    let q = crate::search::encode(&line);
    if russian {
        Some(format!("https://yandex.ru/maps/?text={q}"))
    } else {
        (ukrainian || english || german || polish).then(|| format!("https://www.google.com/maps/search/?api=1&query={q}"))
    }
}

/// The most that is translated at once, in characters.
pub const LONGEST: usize = 1000;
#[derive(Clone, Copy, PartialEq)]
enum Script {
    Latin,
    Cyrillic,
    Other(u32),
}
fn script(c: char) -> Script {
    match c as u32 {
        ..0x250 | 0x1E00..0x1F00 => Script::Latin,
        0x400..0x530 => Script::Cyrillic,
        // Chinese, Japanese and Korean share theirs.
        0x1100..0x1200 | 0x3040..0xD7B0 => Script::Other(0x3040),
        n @ 0x590..0xE00 => Script::Other(n & !0x7F),
        n => Script::Other(n & !0xFF),
    }
}
/// The script of a language, by the name it gives itself.
fn own_script(language: &str) -> Script {
    let name = locales().iter().find(|l| l.code == language).map_or("", |l| l.name());
    name.chars().find(|c| c.is_alphabetic()).map_or(Script::Latin, script)
}
/// What nobody should send away by accident, although it does not look like a key: a sentence about a password, or the words
/// that give a wallet back.
fn private(t: &str) -> bool {
    const ABOUT: [&str; 22] = [
        "password",
        "passwords",
        "passphrase",
        "passcode",
        "pin",
        "secret",
        "seed",
        "mnemonic",
        "credentials",
        "login",
        "cvv",
        "cvc",
        "iban",
        "passwort",
        "kennwort",
        "hasło",
        "пароль",
        "пароли",
        "пин",
        "секрет",
        "логин",
        "contraseña",
    ];
    let words: Vec<String> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    // Also numbered, one below the other.
    let plain: Vec<&String> = words.iter().filter(|w| !w.chars().all(|c| c.is_ascii_digit())).collect();
    let phrase = matches!(plain.len(), 12 | 15 | 18 | 21 | 24) && plain.iter().all(|w| (3..=8).contains(&w.len()) && w.is_ascii()) && !t.contains(['.', ',', '!', '?', '\'']);
    phrase || words.iter().any(|w| ABOUT.contains(&w.as_str()))
}
/// A line for a terminal: it begins with the name of a program and does not end like a sentence.
fn command(t: &str) -> bool {
    const PROGRAMS: [&str; 32] = [
        "sudo",
        "git",
        "npm",
        "npx",
        "pnpm",
        "yarn",
        "bun",
        "pip",
        "pip3",
        "python",
        "python3",
        "node",
        "docker",
        "kubectl",
        "cargo",
        "rustup",
        "apt",
        "apt-get",
        "brew",
        "winget",
        "choco",
        "scoop",
        "curl",
        "wget",
        "ssh",
        "scp",
        "ffmpeg",
        "adb",
        "gh",
        "systemctl",
        "powershell",
        "cd",
    ];
    let first = t.split_whitespace().next().unwrap_or("").trim_start_matches('$');
    let first = if first.is_empty() { t.split_whitespace().nth(1).unwrap_or("") } else { first };
    PROGRAMS.contains(&first) && !t.ends_with(['.', '!', '?'])
}
/// Words in another alphabet than that of the user. Of two languages with the same one nobody can say for sure which it is.
fn foreign(text: &str, language: &str) -> bool {
    let t = text.trim();
    let n = t.chars().count();
    if !(12..=LONGEST).contains(&n) || t.contains("://") || t.contains("www.") || t.split_whitespace().any(|w| w.contains('@') || w.starts_with("--")) {
        return false;
    }
    if private(t) || command(t) {
        return false;
    }
    // Code and paths.
    if t.contains(['{', '}', '\\', '_', '`', '|', '~', '^', '<', '>', '=']) || t.contains("()") || t.contains(";\n") || t.contains("//") {
        return false;
    }
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    let plain = t.chars().filter(|c| c.is_alphabetic() || c.is_whitespace() || matches!(c, '.' | ',' | '!' | '?' | '\'' | '’' | '-')).count();
    if letters < 10 || plain * 100 < n * 88 {
        return false;
    }
    let own = own_script(language);
    let strange = t.chars().filter(|c| c.is_alphabetic() && script(*c) != own).count();
    if strange * 100 < letters * 85 {
        return false;
    }
    let east = t.chars().any(|c| script(c) == Script::Other(0x3040));
    // A name or a title has a word or three, most of them with a capital; a sentence has more.
    let words: Vec<&str> = t.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).collect();
    let small = words.iter().filter(|w| w.starts_with(|c: char| c.is_lowercase() || c.is_alphabetic() && !c.is_uppercase())).count();
    east || words.len() >= 4 && small * 2 >= words.len()
}

/// How much one dollar is in each currency, and when that was asked.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rates {
    pub at: i64,
    /// When nobody answered, or something else than rates.
    pub failed: i64,
    pub per: HashMap<String, f64>,
}
pub const RATES: &str = "https://open.er-api.com/v6/latest/USD";
impl Rates {
    pub fn read(json: &str, at: i64) -> Option<Rates> {
        let v: Value = serde_json::from_str(json).ok()?;
        let per: HashMap<String, f64> = v.get("rates")?.as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64().filter(|r| *r > 0.0)?))).collect();
        (v["result"] == "success" && v["base_code"] == "USD" && per.len() > 20).then_some(Rates { at, failed: 0, per })
    }
    /// They come out once a day. Whoever did not answer is left alone for an hour.
    pub fn fresh(&self, now: i64) -> bool {
        (0..86400).contains(&(now - self.at)) || (0..3600).contains(&(now - self.failed))
    }
    /// Better than none while there is no network.
    pub fn usable(&self, now: i64) -> bool {
        (0..7 * 86400).contains(&(now - self.at))
    }
    pub fn turn(&self, v: f64, from: &str, to: &str) -> Option<f64> {
        Some(v / self.per.get(from)? * self.per.get(to)?)
    }
}
/// `3 870 ₽`, `$12.40`
pub fn amount(v: f64, of: &str, comma: bool) -> String {
    let v = if v >= 100.0 { v.round() } else { (v * 100.0).round() / 100.0 };
    let sign = MONEY.iter().find(|m| m.0 == of).map_or(of, |m| m.1);
    let mut n = calc::show(v, comma);
    if n.len() > 1 && n.as_bytes()[n.len() - 2].is_ascii_punctuation() {
        n.push('0');
    }
    if !comma && matches!(of, "USD" | "EUR" | "GBP" | "JPY" | "INR") {
        format!("{sign}{n}")
    } else {
        format!("{n}\u{a0}{sign}")
    }
}

/// The service takes 500 bytes at a time.
const BITE: usize = 450;
/// Pieces it takes, as large as possible: it understands a sentence better than half of one.
pub fn pieces(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    let mut open = false;
    for l in text.trim().lines().map(str::trim) {
        match lines.last_mut() {
            // Copied from a page, a sentence goes on where the line was full.
            Some(last) if open && !l.is_empty() => *last = format!("{last} {l}"),
            _ => lines.push(l.into()),
        }
        open = l.chars().count() >= 40 && !l.ends_with(['.', '!', '?', ':', ';', '…', '。', '！', '？']);
    }
    let mut out: Vec<String> = vec![];
    let mut more = false;
    for line in &lines {
        let mut rest = line.as_str();
        if let Some(last) = out.last_mut().filter(|l| more && l.len() + 1 + rest.len() <= BITE) {
            last.push('\n');
            last.push_str(rest);
            continue;
        }
        while rest.len() > BITE {
            let head = &rest[..(0..=BITE).rev().find(|i| rest.is_char_boundary(*i)).unwrap_or(0)];
            let cut = head.rfind(['.', '!', '?', '。', '！', '？']).filter(|i| *i > BITE / 4).or_else(|| head.rfind(' ')).filter(|i| *i > 0);
            let cut = cut.map_or(head.len(), |i| i + head[i..].chars().next().map_or(1, char::len_utf8));
            out.push(rest[..cut].into());
            rest = rest[cut..].trim_start();
        }
        out.push(rest.into());
        more = true;
    }
    out.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}
pub const TRANSLATOR: &str = "mymemory.translated.net";
pub fn translation_url(piece: &str) -> String {
    let to = match language_code() {
        "zh" | "zh-cn" | "zh-hans" => "zh-CN",
        "zh-tw" | "zh-hant" => "zh-TW",
        l => l,
    };
    format!("https://api.{TRANSLATOR}/get?q={}&langpair=Autodetect|{to}", crate::search::encode(piece)).replace('|', "%7C")
}
/// `None` when it has not been translated. The service says so in the place of the translation.
pub fn translated(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    let fine = v["responseStatus"].as_i64().or_else(|| v["responseStatus"].as_str()?.parse().ok()) == Some(200);
    let t = v["responseData"]["translatedText"].as_str()?;
    if !fine || v["quotaFinished"].as_bool() == Some(true) || t.trim().is_empty() || t.starts_with("MYMEMORY WARNING") {
        return None;
    }
    let plain = [("&#39;", "'"), ("&#039;", "'"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&nbsp;", " "), ("&#10;", "\n"), ("&amp;", "&")];
    Some(plain.iter().fold(t.to_string(), |t, (a, b)| t.replace(a, b)).trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_as_people_write_them() {
        for (t, v, of) in [
            ("$49", 49.0, "USD"),
            ("$1", 1.0, "USD"),
            (" 49 USD ", 49.0, "USD"),
            ("$49 USD", 49.0, "USD"),
            ("$49 CAD", 49.0, "CAD"),
            ("1 299,99 €", 1299.99, "EUR"),
            ("1\u{a0}299,99\u{a0}€", 1299.99, "EUR"),
            ("€1,299.99", 1299.99, "EUR"),
            ("1.299 €", 1299.0, "EUR"),
            ("$1,299", 1299.0, "USD"),
            ("$1,299,000", 1_299_000.0, "USD"),
            ("$0.125", 0.125, "USD"),
            ("$1.125", 1.125, "USD"),
            ("$1.125M", 1_125_000.0, "USD"),
            ("$1.299,00", 1299.0, "USD"),
            ("5600 AMD", 5600.0, "AMD"),
            ("$4.9", 4.9, "USD"),
            ("£20/month", 20.0, "GBP"),
            ("$1.2M", 1_200_000.0, "USD"),
            ("$49k", 49_000.0, "USD"),
            ("1500 руб.", 1500.0, "RUB"),
            ("99 zł", 99.0, "PLN"),
            ("CHF 12.50", 12.5, "CHF"),
        ] {
            let p = price(t).unwrap_or_else(|| panic!("{t}"));
            assert!((p.0 - v).abs() < 1e-6 && p.1 == of, "{t}: {p:?}");
        }
        for t in [
            "$HOME",
            "49",
            "$",
            "$10-20",
            "$1.2.3",
            "$1,29,9",
            "echo $1",
            "AMD 5600",
            "Try 2",
            "try 2",
            "2 try",
            "$1.125.000",
            "5 euros for me",
            "$x1",
            "1 299",
            "$5/10",
            "12.05.2026",
            "$0",
            "10 k",
            "$12,3456789",
            "€",
            "",
        ] {
            assert_eq!(price(t), None, "{t}");
        }
    }
    #[test]
    fn ones_own_money_needs_no_help() {
        assert_eq!(grasp("1500 ₽", "RUB", "ru"), None);
        assert_eq!(grasp("$5", "RUB", "ru"), Some(Grasp::Price(5.0, "USD")));
    }
    #[test]
    fn amounts_read_well() {
        assert_eq!(amount(3870.4, "RUB", true), "3 870\u{a0}₽".replace(' ', &calc::show(1000.0, true)[1..calc::show(1000.0, true).len() - 3]));
        assert_eq!(amount(12.4, "USD", false), "$12.40");
        assert_eq!(amount(12.0, "USD", false), "$12");
        assert_eq!(amount(0.5, "PLN", true), "0,50\u{a0}zł");
    }
    #[test]
    fn addresses_have_a_street_and_a_number() {
        for t in [
            "ул. Ленина, 5",
            "г. Москва, ул. Тверская, д. 12, кв. 4",
            "Невский проспект, 28",
            "Санкт-Петербург, наб. Фонтанки 15",
            "ул.Пушкина 10а",
            "221B Baker Street, London",
            "1600 Pennsylvania Avenue NW, Washington",
            "Hauptstraße 12, 10115 Berlin",
            "ul. Długa 7, Warszawa",
        ] {
            assert!(place(t).is_some(), "{t}");
        }
        for t in [
            "встретимся на улице в 5",
            "На улице сегодня холодно, минус 20",
            "проспект изданий 2026",
            "5 минут до дома",
            "I live down the street",
            "2 days of Way too much",
            "площадь 45 м²",
            "https://example.com/Baker Street 5",
            "Drive 3 is full",
        ] {
            assert_eq!(place(t), None, "{t}");
        }
        assert!(place("ул. Ленина, 5").unwrap().starts_with("https://yandex.ru/maps/?text="));
        assert!(place("вул. Хрещатик, 22, Київ").unwrap().starts_with("https://www.google.com/maps/"));
    }
    #[test]
    fn sentences_in_another_alphabet() {
        let is = |t: &str| foreign(t, "ru");
        assert!(is("The deadline was moved to Friday because of the client."));
        assert!(is("Guten Morgen, wie geht es dir heute?"));
        assert!(is("明日の会議は午後三時に変更されました。"));
        for t in [
            "Привет, как дела у тебя сегодня?",
            "Northern Lights",
            "The Quiet Hours of The Night",
            "npm install --save react",
            "let x = foo(bar) in the scope of it",
            r"C:\Program Files\some thing here",
            "write to me at someone@example.com please",
            "see https://example.com for more about this",
            "my_variable is not the same as that",
            "AB12-CD34-EF56-GH78",
            "Скачай Visual Studio Code и открой там папку",
            "hello there",
        ] {
            assert!(!is(t), "{t}");
        }
        for t in [
            "abandon ability able about above absent absorb abstract absurd abuse access accident",
            "1. abandon\n2. ability\n3. able\n4. about\n5. above\n6. absent\n7. absorb\n8. abstract\n9. absurd\n10. abuse\n11. access\n12. accident",
            "The password for the office wifi is sunflower",
            "git push origin master",
            "$ sudo apt install nginx",
        ] {
            assert!(!is(t), "{t}");
        }
        assert!(is("Please push it before noon so that we can test"));
        assert!(foreign("Завтра встреча перенесена на три часа", "en"));
        assert!(!foreign("Guten Morgen, wie geht es dir heute?", "en"), "nobody can tell");
        assert!(!is(&"many words here ".repeat(80)));
    }
    #[test]
    fn secrets_are_never_for_others() {
        let key = format!("here is the key for the server ghp_{}1", "x".repeat(35));
        assert_eq!(grasp(&key, "RUB", "ru"), None);
    }
    #[test]
    fn rates_are_whole_or_not_at_all() {
        let many: String = (0..30).map(|i| format!(r#","X{i}":{}"#, i + 1)).collect();
        let good = format!(r#"{{"result":"success","base_code":"USD","rates":{{"USD":1,"RUB":80,"EUR":0.5{many}}}}}"#);
        let r = Rates::read(&good, 1000).unwrap();
        assert_eq!(r.turn(49.0, "USD", "RUB"), Some(3920.0));
        assert_eq!(r.turn(1.0, "EUR", "RUB"), Some(160.0));
        assert_eq!(r.turn(1.0, "EUR", "ZZZ"), None);
        assert!(r.fresh(2000) && !r.fresh(90_000) && Rates { failed: 89_000, ..r.clone() }.fresh(90_000) && r.usable(90_000) && !r.usable(900_000) && !r.usable(0));
        for bad in ["", "{}", r#"{"result":"error"}"#, &good.replace("success", "error"), r#"{"result":"success","base_code":"USD","rates":{"USD":1}}"#] {
            assert_eq!(Rates::read(bad, 0), None);
        }
    }
    #[test]
    fn long_texts_go_in_pieces_and_nothing_is_lost() {
        for t in ["One sentence. ".repeat(70), "слово ".repeat(160), "я".repeat(1000), "a\n\nb".into(), "長い。".repeat(300)] {
            let p = pieces(&t);
            assert!(p.iter().all(|p| p.len() <= BITE && !p.is_empty()));
            let all = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            assert_eq!(all(&p.concat()), all(&t));
        }
    }
    #[test]
    fn a_sentence_is_not_cut_where_the_page_ended() {
        let page = "The committee has decided to move the whole\nmeeting to the next week.\nBring:\ntea\n\ncups";
        assert_eq!(pieces(page), ["The committee has decided to move the whole meeting to the next week.\nBring:\ntea\n\ncups"]);
    }
    #[test]
    fn a_refusal_is_no_translation() {
        let say = |status: &str, quota: bool, t: &str| translated(&format!(r#"{{"responseData":{{"translatedText":"{t}"}},"quotaFinished":{quota},"responseStatus":{status}}}"#));
        assert_eq!(say("200", false, "Tom &amp; Ann&#39;s"), Some("Tom & Ann's".into()));
        assert_eq!(say("\"200\"", false, "a"), Some("a".into()));
        assert_eq!(say("\"403\"", false, "INVALID"), None);
        assert_eq!(say("200", true, "a"), None);
        assert_eq!(say("200", false, "MYMEMORY WARNING: YOU USED ALL"), None);
        assert_eq!(translated("oops"), None);
    }
}
