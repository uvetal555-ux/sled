//! Which song is playing, and which of the words that lrclib.net knows belong to it. What people upload is called in every
//! possible way, is slowed down, sped up and mixed anew, and says who uploaded it in place of who sings.
use crate::lyrics::{parse, spread, Line};
use crate::search::encode;
use serde::Deserialize;

/// Two recordings of a song that differ by more than this are not the same one, and the words would come too early or
/// too late.
const APART: f64 = 3.0;
/// How much longer a slowed song gets, and how much shorter a fast one.
const SLOWER: std::ops::RangeInclusive<f64> = 0.985..=1.75;
const FASTER: std::ops::RangeInclusive<f64> = 0.55..=1.015;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Slow,
    Fast,
}

/// The words of what is playing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub lines: Vec<Line>,
    /// The times are those of the singer, and not only a guess.
    pub timed: bool,
}

/// Small capitals from A to Z, with something else in place of the one that does not exist.
const CAPS: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀꜱᴛᴜᴠᴡ∅ʏᴢ";
/// The name in ordinary letters. Some type "й" as two characters.
fn tidy(s: &str) -> String {
    let s: String = s.replace("и\u{306}", "й").replace("И\u{306}", "Й").replace("е\u{308}", "ё").replace("Е\u{308}", "Ё");
    s.chars().filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}')).map(plain).collect()
}
/// Letters that only look different: 𝖘𝖑𝖔𝖜𝖊𝖉, ｓｌｏｗｅｄ, ⓢⓛⓞⓦⓔⓓ, ꜱʟᴏᴡᴇᴅ.
fn plain(c: char) -> char {
    let letter = |i: u32| (if i % 52 < 26 { b'A' + (i % 52) as u8 } else { b'a' + (i % 52 - 26) as u8 }) as char;
    match c as u32 {
        n @ 0x1D400..=0x1D6A3 => letter(n - 0x1D400),
        n @ 0x1D7CE..=0x1D7FF => (b'0' + ((n - 0x1D7CE) % 10) as u8) as char,
        n @ 0xFF01..=0xFF5E => char::from_u32(n - 0xFEE0).unwrap_or(c),
        n @ 0x24B6..=0x24CF => (b'A' + (n - 0x24B6) as u8) as char,
        n @ 0x24D0..=0x24E9 => (b'a' + (n - 0x24D0) as u8) as char,
        _ => match c {
            c if CAPS.contains(c) => CAPS.chars().position(|k| k == c).map_or(c, |i| (b'a' + i as u8) as char),
            'ℎ' => 'h',
            'ℯ' => 'e',
            'ℊ' => 'g',
            'ℴ' => 'o',
            'ℬ' => 'B',
            'ℰ' => 'E',
            'ℱ' => 'F',
            'ℋ' | 'ℌ' | 'ℍ' => 'H',
            'ℐ' | 'ℑ' => 'I',
            'ℒ' => 'L',
            'ℳ' => 'M',
            'ℛ' | 'ℜ' | 'ℝ' => 'R',
            'ℭ' | 'ℂ' => 'C',
            'ℕ' => 'N',
            'ℙ' => 'P',
            'ℚ' => 'Q',
            'ℤ' | 'ℨ' => 'Z',
            '【' | '「' | '『' => '[',
            '】' | '」' | '』' => ']',
            '’' | '`' | '´' => '\'',
            c if c.is_whitespace() => ' ',
            c => c,
        },
    }
}

/// Words to compare: small letters and digits, nothing else.
fn words(s: &str) -> Vec<String> {
    let s: String = tidy(s).chars().filter(|c| *c != '\'').flat_map(char::to_lowercase).map(|c| if c == 'ё' { 'е' } else { c }).collect();
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}
/// Words as they sound, so that "Молчат Дома" and "Molchat Doma" are the same.
fn sound(s: &str) -> Vec<String> {
    let latin = |c: char| match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' | 'э' | 'є' => "e",
        'ж' => "zh",
        'з' => "z",
        'и' | 'й' | 'ы' | 'і' => "i",
        'ї' => "ii",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "h",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ю' => "iu",
        'я' => "ia",
        'à'..='å' => "a",
        'ç' | 'ć' | 'č' => "c",
        'è'..='ë' | 'ę' => "e",
        'ì'..='ï' | 'ı' => "i",
        'ñ' | 'ń' => "n",
        'ò'..='ö' | 'ø' => "o",
        'ù'..='ü' => "u",
        'ý' | 'ÿ' => "i",
        'ł' => "l",
        'ś' | 'š' | 'ş' => "s",
        'ź' | 'ż' | 'ž' => "z",
        'ğ' => "g",
        'ß' => "ss",
        _ => "",
    };
    let one = |w: String| {
        let mut out = String::new();
        for c in w.chars() {
            match latin(c) {
                "" if matches!(c, 'ь' | 'ъ') => {}
                "" => out.push(if c == 'y' || c == 'j' { 'i' } else { c }),
                l => out.push_str(l),
            }
        }
        out.replace("kh", "h").replace("ph", "f").replace("ii", "i")
    };
    words(s).into_iter().map(one).filter(|w| !w.is_empty()).collect()
}
/// Where these words stand in a row among those.
fn within(these: &[String], those: &[String]) -> Option<usize> {
    if these.is_empty() {
        return None;
    }
    those.windows(these.len()).position(|w| w == these)
}
/// `Mr.Kitty` and `mrkitty` are the same.
fn alike(a: &[String], b: &[String]) -> bool {
    !a.is_empty() && a.concat() == b.concat()
}

/// The same but for one letter: "Фараон" and "Pharaoh".
fn near(a: &[String], b: &[String]) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.concat().chars().collect(), b.concat().chars().collect());
    let (short, long) = if a.len() < b.len() { (&a, &b) } else { (&b, &a) };
    let same = short.iter().zip(long).take_while(|(x, y)| x == y).count();
    let rest = |v: &[char]| v.iter().skip(same + 1).copied().collect::<Vec<_>>();
    short.len() >= 6 && (short.len() == long.len() && rest(long) == rest(short) || short.len() + 1 == long.len() && rest(long) == short[same..])
}

const SLOW: [&str; 6] = ["slowed", "slow", "reverb", "замедленная", "замедленный", "замедлено"];
const FAST: [&str; 8] = ["sped", "spedup", "speedup", "speeded", "nightcore", "ускоренная", "ускоренный", "ускорено"];
const MIXED: [&str; 14] = ["remix", "remixed", "rmx", "ремикс", "bootleg", "flip", "mashup", "мэшап", "mix", "rework", "vip", "cover", "кавер", "live"];
/// They say what kind of remix or how slow, and are no part of a name when one of the above follows.
const KIND: [&str; 34] = [
    "super",
    "ultra",
    "extra",
    "extremely",
    "mega",
    "perfectly",
    "best",
    "more",
    "phonk",
    "techno",
    "house",
    "deep",
    "hardstyle",
    "hard",
    "dnb",
    "drill",
    "jersey",
    "club",
    "funk",
    "trap",
    "bass",
    "tiktok",
    "tik",
    "tok",
    "тик",
    "ток",
    "lofi",
    "edm",
    "rave",
    "breakcore",
    "jungle",
    "amapiano",
    "official",
    "the",
];
/// Nothing is sung there.
const SILENT: [&str; 7] = ["instrumental", "instrumentals", "karaoke", "минус", "караоке", "минусовка", "инструментал"];
/// What players and sites add at the end.
const EXTRA: [&str; 27] = [
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "remaster",
    "remastered",
    "version",
    "ver",
    "edit",
    "feat",
    "ft",
    "prod",
    "explicit",
    "клип",
    "премьера",
    "текст",
    "hd",
    "4k",
    "8d",
    "mp3",
    "wav",
    "boosted",
    "snippet",
    "tiktok",
];
/// After these comes somebody who is neither the singer nor the song.
const ALSO: [&str; 6] = ["feat", "ft", "featuring", "prod", "при", "with"];

/// Another recording, by the same singer.
const ANEW: [&str; 7] = ["acoustic", "unplugged", "demo", "акустика", "акустическая", "акустический", "демо"];

fn is(list: &[&str], w: &str) -> bool {
    list.contains(&w)
}

/// What the name of an upload says.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    /// The names in it, in the order in which they stand.
    parts: Vec<String>,
    pace: Option<Pace>,
    mixed: bool,
    silent: bool,
    /// Something was cut off without brackets, and what is left may have the name of the uploader in it.
    loose: bool,
}

/// Where words stand in the name of an upload.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Brackets,
    /// Another part follows. This one may be a singer: Little Mix.
    First,
    Rest,
}
impl Told {
    /// Take note of what these words say about the recording. Where the first of them stands, if anywhere.
    fn note(&mut self, w: &[String], place: At) -> Option<usize> {
        let mut first = None;
        for (i, x) in w.iter().enumerate() {
            let next = w.get(i + 1).map_or("", |s| s.as_str());
            let before = if i > 0 { w[i - 1].as_str() } else { "" };
            let slow = is(&SLOW, x) && (x != "slow" || is(&["reverb", "version"], next));
            let fast = is(&FAST, x) || x == "speed" && next == "up";
            let loud = x == "bass" && next.starts_with("boost");
            // "Slowed remix" is only slowed.
            let paced = is(&SLOW, before) || is(&FAST, before) || before == "up";
            let sure = !is(&["mix", "live", "vip", "flip", "cover"], x) || place != At::First && i > 0 && i + 1 == w.len() || place == At::Brackets;
            let mixed = is(&MIXED, x) && sure;
            let anew = is(&ANEW, x) && (place == At::Brackets || place == At::Rest && i > 0) || x == "live" && place != At::First && is(&["at", "from"], next);
            self.pace = self.pace.or(fast.then_some(Pace::Fast)).or(slow.then_some(Pace::Slow));
            self.mixed |= mixed && !paced || anew;
            self.silent |= is(&SILENT, x) || x == "type" && next == "beat";
            if slow || fast || loud || mixed || is(&SILENT, x) || anew && place == At::Brackets {
                first = first.or(Some(i));
            }
        }
        // The words before it that only say how.
        first.map(|mut i| {
            while i > 0 && is(&KIND, &w[i - 1]) {
                i -= 1;
            }
            i
        })
    }
}

/// Take the first `n` words of a text as they are written.
fn head(s: &str, n: usize) -> &str {
    let mut seen = 0;
    let mut inside = false;
    for (i, c) in s.char_indices() {
        let part = c.is_alphanumeric() || inside && c == '\'';
        if part && !inside {
            if seen == n {
                return &s[..i];
            }
            seen += 1;
        }
        inside = part;
    }
    s
}
fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphanumeric() && !"!?.)]$*".contains(c)).trim_start_matches(['.', '!', '?', ')', ']', '*']).trim()
}

/// "Lanterns (At Sea + Bass)": more bass is no part of a name.
fn louder(s: &str) -> String {
    let mut out = String::new();
    for (i, piece) in s.split('+').enumerate() {
        let rest = piece.trim_start();
        let bass = i > 0 && rest.get(..4).is_some_and(|b| b.eq_ignore_ascii_case("bass"));
        match rest.get(4..).filter(|r| bass && !r.starts_with(char::is_alphanumeric)) {
            Some(r) => out.push_str(r),
            None => {
                out.push_str(if i > 0 { "+" } else { "" });
                out.push_str(piece);
            }
        }
    }
    out
}

fn read(name: &str) -> Told {
    let mut t = Told::default();
    let mut s = louder(&tidy(name));
    // What stands in brackets is a remark, or a part of the name.
    for (a, b) in [('(', ')'), ('[', ']'), ('{', '}'), ('|', '|')] {
        let mut from = 0;
        while let Some(i) = s[from..].find(a).map(|i| i + from) {
            let Some(j) = s[i + 1..].find(b).map(|j| i + 1 + j) else {
                // Cut off by somebody who had no room for all of it.
                if a != '|' && t.note(&words(&s[i..]), At::Brackets).is_some() {
                    s.truncate(i);
                }
                break;
            };
            let w = words(&s[i..j]);
            if t.note(&w, At::Brackets).is_some() || a != '|' && w.iter().enumerate().any(|(n, w)| is(&EXTRA, w) || is(&ALSO, w) && (n == 0 || !is(&["with", "при"], w))) || w.is_empty() {
                // What follows is another part.
                s.replace_range(i..=j, " | ");
                from = i + 3;
            } else {
                from = j + usize::from(a != '|');
            }
        }
    }
    let all = split(&s);
    let before = Told { parts: vec![], ..t.clone() };
    let last = all.iter().rposition(|p| !words(p).is_empty()).unwrap_or(0);
    for (n, part) in all.iter().copied().enumerate() {
        let mut part = part;
        let mut w = words(part);
        // A number in a list of songs.
        let number = w.first().filter(|n| w.len() > 1 && n.len() < 3 && n.bytes().all(|b| b.is_ascii_digit()));
        if let Some(rest) = number.and_then(|n| part.trim_start().strip_prefix(n.as_str())?.strip_prefix(". ")) {
            part = rest;
            w.remove(0);
        }
        // "Feat. Somebody" on its own.
        if w.first().is_some_and(|x| is(&["feat", "ft", "featuring", "prod"], x)) {
            continue;
        }
        if let Some(i) = t.note(&w, if n == 0 && last > 0 { At::First } else { At::Rest }) {
            if i > 0 {
                t.loose = true;
                part = head(part, i);
                w.truncate(i);
            } else {
                // "Nightcore Lanterns": the remark comes first.
                let said = |x: &String| is(&SILENT, x) || is(&SLOW, x) || is(&FAST, x) || is(&KIND, x) || is(&MIXED, x) || is(&EXTRA, x) || is(&["speed", "up", "and", "n", "x"], x);
                let n = w.iter().take_while(|x| said(x)).count();
                let rest = head(part, n).len();
                part = &part[rest..];
                w.drain(..n);
            }
        }
        if let Some(i) = w.iter().position(|x| is(&ALSO, x) && x != "with" && x != "при").filter(|i| *i > 0) {
            part = head(part, i);
            w.truncate(i);
        }
        // A song may be called "Video Games", so only the last words count.
        while w.len() > 1 && w.last().is_some_and(|x| is(&EXTRA, x)) || w.len() > 2 && is(&EXTRA, &w[w.len() - 2]) && w[w.len() - 1].bytes().all(|b| b.is_ascii_digit()) {
            w.pop();
            part = head(part, w.len());
        }
        let year = |x: &String| x.len() == 4 && x.bytes().all(|b| b.is_ascii_digit());
        let only = w.iter().all(|x| is(&EXTRA, x) || year(x)) && w.iter().any(|x| is(&EXTRA, x));
        let part = trim(part);
        if !w.is_empty() && !only && !part.is_empty() {
            t.parts.push(part.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    // A song called "Audio", "Flip" or "Karaoke".
    if let (true, Some(p)) = (t.parts.is_empty(), all.iter().find(|p| !words(p).is_empty())) {
        t = Told { parts: vec![trim(p).to_string()], ..before };
    }
    t
}
/// "Artist - Song", and the other ways to write it.
fn split(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    let all: Vec<(usize, char)> = s.char_indices().collect();
    for (k, &(i, c)) in all.iter().enumerate() {
        let space = |o: Option<&(usize, char)>| o.is_none_or(|o| o.1 == ' ');
        let near = space(k.checked_sub(1).and_then(|k| all.get(k))) || space(all.get(k + 1));
        let cut = match c {
            '-' | '~' | '_' => near,
            '–' | '—' | '|' | '•' | '·' | '«' | '»' | '"' | '“' | '”' => true,
            '/' => near || all.get(k + 1).is_some_and(|n| n.1 == '/'),
            _ => false,
        };
        if cut && i >= from {
            out.push(&s[from..i]);
            from = i + c.len_utf8();
        }
    }
    out.push(&s[from..]);
    out
}

fn cyrillic(s: &str) -> bool {
    s.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я'))
}
/// A song may be half English, and somebody may type a few letters in the wrong layout.
fn in_russian<'a>(text: impl Iterator<Item = &'a str>) -> bool {
    let (mut all, mut ours) = (0, 0);
    for c in text.flat_map(str::chars).filter(|c| c.is_alphabetic()) {
        all += 1;
        ours += usize::from(matches!(c, 'а'..='я' | 'А'..='Я'));
    }
    ours * 10 > all
}
/// Several singers, each of them on their own.
fn singers(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let low = |w: &str| w.to_lowercase();
    for w in s.replace([',', '&', ';', '/', '+', '•', '×'], " , ").split_whitespace() {
        if matches!(low(w).as_str(), "," | "x" | "х" | "feat" | "feat." | "ft" | "ft." | "featuring" | "and" | "и" | "vs" | "vs." | "with") {
            out.push(String::new());
        } else {
            let last = out.last_mut().unwrap();
            last.push_str(if last.is_empty() { "" } else { " " });
            last.push_str(w);
        }
    }
    out.retain(|s| !words(s).is_empty());
    out
}
/// The first of several singers. "And" may be a part of a name.
fn lead(s: &str) -> &str {
    let cut = [",", "&", ";", " x ", " X ", " х ", " Х ", "×", "+", " feat", " ft", " vs"].iter().filter_map(|c| s.find(c)).filter(|i| *i > 0).min();
    s[..cut.unwrap_or(s.len())].trim()
}
/// Without what is in brackets.
fn bare(s: &str) -> String {
    let mut out = String::new();
    let mut deep = 0;
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => deep += 1,
            ')' | ']' | '}' => deep = (deep - 1).max(0),
            c if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if words(&out).is_empty() {
        s.to_string()
    } else {
        out
    }
}
/// The channel of a singer, without what the site makes of the name.
fn channel(a: &str) -> String {
    let s = tidy(a);
    let s = s.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    s.strip_suffix("Official").or(s.strip_suffix("official")).filter(|s| !s.trim().is_empty()).unwrap_or(s).trim().to_string()
}

/// What is playing.
#[derive(Clone, Debug)]
pub struct Tune {
    title: String,
    seconds: f64,
    told: Told,
    channel: String,
    /// All words of the title.
    said: Vec<String>,
    /// Everybody who may be the singer, each on their own.
    who: Vec<Vec<String>>,
}
impl Tune {
    pub fn new(title: &str, artist: &str, seconds: f64) -> Tune {
        let told = read(title);
        let whole = tidy(title);
        let pieces = whole.split(['(', ')', '[', ']', '{', '}', '|']).flat_map(split);
        let parts: Vec<String> = pieces.map(String::from).chain(told.parts.iter().flat_map(|p| [p.clone(), bare(p)])).collect();
        let mut who: Vec<_> = parts.iter().flat_map(|p| singers(p).into_iter().chain([p.clone()])).map(|p| sound(&p)).filter(|w| !w.is_empty()).collect();
        who.sort();
        who.dedup();
        Tune { title: title.trim().to_string(), seconds, told, channel: channel(artist), said: sound(title), who }
    }

    /// The questions for lrclib.net, one after the other until there is an answer. The search wants every word that it is
    /// given, in any order.
    pub fn questions(&self) -> Vec<String> {
        if self.told.silent {
            return vec![];
        }
        let parts: Vec<String> = self.told.parts.iter().map(|p| bare(p)).collect();
        let channel = lead(&self.channel);
        let get = |t: &str, a: &str| format!("https://lrclib.net/api/get?track_name={}&artist_name={}&duration={}", encode(t), encode(a), self.seconds.round());
        let any = |q: &[&str]| format!("https://lrclib.net/api/search?q={}", encode(&words(&q.join(" ")).join(" ")));
        let title = |t: &str| format!("https://lrclib.net/api/search?track_name={}", encode(&words(t).join(" ")));
        let mut out = vec![];
        // This very recording. The times of slowed ones are often wrong there, and need something to compare with.
        if self.told.pace.is_none() {
            match parts.as_slice() {
                [t] if !self.told.mixed => out.push(get(t, &self.channel)),
                _ => out.push(get(&self.title, &self.channel)),
            }
        }
        match parts.as_slice() {
            [] => {}
            // What is in brackets may be half of the name, and other songs may be called like the first half.
            [t] => {
                let full = &self.told.parts[0];
                out.extend([any(&[t, channel]), any(&[full]), title(full), any(&[t])]);
            }
            // "Lanterns - Radio Edit" by the one who plays it.
            [a, b] => out.extend([any(&[lead(a), b]), any(&[a, channel]), title(b), title(a)]),
            [a, b, c, ..] => out.extend([any(&[lead(a), b]), any(&[b, c]), any(&[lead(a), c]), any(&[a, channel]), title(b)]),
        }
        let mut seen = vec![];
        out.retain(|u| {
            !seen.contains(u) && !u.ends_with('=') && {
                seen.push(u.clone());
                true
            }
        });
        out
    }

    /// How sure it is that an entry is about this song: 0 is not at all.
    fn sure(&self, k: &Known) -> u32 {
        // What comes after a dash may be "Live at Wembley", and then what comes before it has to be right as well.
        let told = |p: &Vec<String>| within(p, &self.said).is_some() || k.singers.iter().any(|s| alike(s, p));
        let mine = |i: usize| i == 0 || k.parts[..i].iter().all(told);
        k.parts.iter().enumerate().filter(|(i, _)| mine(*i)).map(|(_, title)| self.sure_of(title, k)).max().unwrap_or(0).max(self.sure_of(&k.full, k))
    }
    fn sure_of(&self, title: &[String], k: &Known) -> u32 {
        let Some(at) = within(title, &self.said) else { return 0 };
        let end = at + title.len();
        // "Future Shore" is not "Future", unless the title is one run of words.
        let free = self.told.parts.len() < 2 || self.told.loose;
        let apart = |w: &[String]| (free || self.who.iter().any(|o| alike(o, w))) && (within(w, &self.said[..at]).is_some() || within(w, &self.said[end..]).is_some());
        let channel = sound(&self.channel);
        let singer = |a: &[String]| apart(a) || alike(a, &channel) || a.concat().len() > 3 && within(a, &channel).is_some();
        let who = k.singers.iter().any(|a| singer(a)) || k.singers.iter().chain(&k.parts).any(|a| a != title && (singer(a) || self.told.parts.iter().any(|p| near(&sound(lead(p)), a))));
        // The title may be one of the parts, or only some words of it.
        let whole = self.told.parts.iter().any(|p| alike(&sound(p), title) || alike(&sound(&bare(p)), title));
        match (who, whole) {
            (true, true) => 3,
            (true, false) if title.concat().chars().count() > 3 => 2,
            _ => u32::from(whole && self.told.parts.len() == 1),
        }
    }

    /// The words of this song from everything that was found so far.
    pub fn choose(&self, found: &[Entry]) -> Option<Words> {
        // Russian words in Latin letters are of no use to somebody who reads Russian names.
        let russian = !self.told.parts.is_empty() && self.told.parts.iter().all(|p| cyrillic(p));
        // An upload is often there itself, but without words, and would hide the song that it was made of.
        let mut known: Vec<Known> = found.iter().filter_map(Known::new).filter(|k| !k.lines.is_empty() || k.text.is_some()).collect();
        if russian {
            for k in &mut known {
                if !in_russian(k.lines.iter().map(|l| l.text.as_str())) {
                    k.lines.clear();
                }
                k.text.take_if(|t| !in_russian([t.as_str()].into_iter()));
            }
            known.retain(|k| !k.lines.is_empty() || k.text.is_some());
        }
        // Exactly what the player says.
        let same = |k: &Known| k.whole == self.said && k.singers.iter().any(|s| alike(s, &sound(&self.channel))) && (k.seconds - self.seconds).abs() <= APART;
        if let Some(k) = known.iter().find(|k| self.told.pace.is_none() && !k.lines.is_empty() && same(k)) {
            return Some(Words { lines: k.lines.clone(), timed: true });
        }
        let rated: Vec<(u32, &Known)> = known.iter().map(|k| (self.sure(k), k)).collect();
        let best = rated.iter().map(|r| r.0).max().filter(|b| *b > 0)?;
        let mut mine: Vec<&Known> = rated.into_iter().filter(|r| r.0 == best).map(|r| r.1).collect();
        if best == 1 {
            mine = self.alone(mine)?;
        }
        let words = |k: &Known, by: f64| {
            let mut lines = k.lines.clone();
            lines.iter_mut().for_each(|l| l.at *= by);
            Words { lines, timed: true }
        };
        let off = |k: &Known| (k.seconds - self.seconds).abs();
        let mut timed: Vec<&Known> = mine.iter().copied().filter(|k| !k.lines.is_empty()).collect();
        timed.sort_by(|a, b| off(a).total_cmp(&off(b)));
        let first = usual(&timed);
        let this = timed.iter().find(|k| off(k) <= APART && (k.told.pace == self.told.pace || self.told.pace.is_none()) && self.agrees(k));
        if let Some(k) = this {
            // Some have given a slowed song the times of the one it was made of.
            let copied = first.filter(|f| k.told.pace.is_some() && (k.seconds / f.seconds - 1.0).abs() > 0.03 && same_times(k, f));
            return Some(words(k, copied.map_or(1.0, |f| k.seconds / f.seconds)));
        }
        if let (Some(pace), false) = (self.told.pace, self.told.mixed) {
            let range = if pace == Pace::Slow { SLOWER } else { FASTER };
            if let Some(f) = first.filter(|f| range.contains(&(self.seconds / f.seconds))) {
                return Some(words(f, self.seconds / f.seconds));
            }
        }
        // Without times, or with those of another recording.
        let text = |k: &&&Known| {
            k.text.as_deref().filter(|t| !t.trim().is_empty()).map(String::from).or_else(|| (!k.lines.is_empty()).then(|| k.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")))
        };
        mine.sort_by(|a, b| (a.told.mixed, off(a)).partial_cmp(&(b.told.mixed, off(b))).unwrap_or(std::cmp::Ordering::Equal));
        let lines = spread(&mine.iter().find_map(|k| text(&k))?, self.seconds);
        (!lines.is_empty()).then_some(Words { lines, timed: false })
    }
    /// A remix of the same length as the song is still not the song, and the other way round.
    fn agrees(&self, k: &Known) -> bool {
        k.told.mixed == self.told.mixed || self.told.mixed && (k.seconds - self.seconds).abs() < 1.0
    }
    /// The title alone does not tell much. It has to be long, and nearly all songs of that name by the same singer.
    fn alone<'a>(&self, mut mine: Vec<&'a Known>) -> Option<Vec<&'a Known>> {
        // "Shut Up" is not "Shut Up (And Sleep With Me)".
        let name = sound(&self.told.parts[0]);
        if mine.iter().any(|k| alike(&k.full, &name)) {
            mine.retain(|k| alike(&k.full, &name));
        }
        let long = mine.first()?.parts[0].concat().chars().count().max(if alike(&mine[0].full, &name) { name.concat().chars().count() } else { 0 });
        let shared = |a: &Known, b: &Known| a.singers.iter().any(|s| b.singers.iter().any(|o| alike(s, o)));
        // The songs of the one who has most of them, and how many there are of all.
        let most = |from: &[&'a Known]| {
            let of = |k: &Known| from.iter().copied().filter(|o| shared(o, k)).collect::<Vec<_>>();
            from.iter().map(|k| of(k)).max_by_key(Vec::len).unwrap_or_default()
        };
        let mut own = most(&mine);
        let enough = |n: usize, all: usize| n * 10 >= all * 6 && (n > 1 || long >= 14) && long >= 7;
        if self.told.pace.is_some() || self.told.mixed {
            return enough(own.len(), mine.len()).then_some(own);
        }
        // Somebody else may have a song of that name, but hardly one of that length.
        let close = |all: &[&'a Known]| all.iter().copied().filter(|k| (k.seconds - self.seconds).abs() <= APART).collect::<Vec<_>>();
        let near = close(&own);
        if enough(own.len(), mine.len()) && !near.is_empty() {
            return Some(near);
        }
        let near = close(&mine);
        if long >= 14 && !near.is_empty() {
            let one = most(&near);
            return (one.len() == near.len()).then_some(one);
        }
        // An upload that does not say what was done to it. The words are the same all the same.
        let many = own.len() * 10 >= mine.len() * 8;
        own.retain(|k| (0.55..=1.75).contains(&(self.seconds / k.seconds)));
        // Several questions may bring the same entry.
        let apart = own.iter().map(|k| k.seconds.to_bits()).collect::<std::collections::HashSet<_>>().len();
        (long >= 14 && apart >= 3 && many).then_some(own)
    }
}

/// The recording that most have: neither slowed nor mixed.
fn usual<'a>(all: &[&'a Known]) -> Option<&'a Known> {
    let own = || all.iter().copied().filter(|k| k.told.pace.is_none() && !k.told.mixed && k.seconds > 0.0);
    own().max_by_key(|k| own().filter(|o| (o.seconds - k.seconds).abs() <= 2.0).count())
}
/// Do both sing the same line at the same moment, although one is longer?
fn same_times(a: &Known, b: &Known) -> bool {
    let sung = |k: &Known| k.lines.iter().filter(|l| !l.text.is_empty()).map(|l| l.at).collect::<Vec<_>>();
    let (a, b) = (sung(a), sung(b));
    let n = a.len().min(b.len());
    let close = a.iter().zip(&b).filter(|(a, b)| (*a - *b).abs() < 1.0).count();
    n > 3 && close * 10 >= n * 8
}

/// What lrclib.net knows about a recording.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}
/// An answer has one entry or many.
pub fn entries(json: &str) -> Vec<Entry> {
    serde_json::from_str::<Vec<Entry>>(json).or_else(|_| serde_json::from_str::<Entry>(json).map(|e| vec![e])).unwrap_or_default()
}

struct Known {
    /// Every word of the title.
    whole: Vec<String>,
    /// Its names, brackets left out. One of them is the title.
    parts: Vec<Vec<String>>,
    /// The first of them with what is in its brackets.
    full: Vec<String>,
    /// Each on their own, and at last all together.
    singers: Vec<Vec<String>>,
    told: Told,
    seconds: f64,
    lines: Vec<Line>,
    text: Option<String>,
}
impl Known {
    fn new(e: &Entry) -> Option<Known> {
        let (title, artist) = (e.track_name.as_deref()?, e.artist_name.as_deref()?);
        let told = read(title);
        let parts: Vec<_> = told.parts.iter().map(|p| sound(&bare(p))).filter(|p| !p.is_empty()).collect();
        let singers = singers(artist).iter().map(|s| sound(s)).chain([sound(&channel(artist))]).filter(|w| !w.is_empty()).collect();
        let lines = e.synced_lyrics.as_deref().map(parse).unwrap_or_default();
        let full = told.parts.first().map(|p| sound(p)).unwrap_or_default();
        let text = e.plain_lyrics.clone().filter(|t| !t.trim().is_empty());
        (!parts.is_empty()).then(|| Known { whole: sound(title), parts, full, singers, seconds: e.duration.unwrap_or(0.0), lines, text, told })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn told(name: &str) -> (Vec<String>, Option<Pace>, bool) {
        let t = read(name);
        (t.parts, t.pace, t.mixed)
    }
    fn entry(title: &str, artist: &str, seconds: f64, times: &[f64]) -> serde_json::Value {
        let lrc = times.iter().enumerate().map(|(i, t)| format!("[{:02}:{:05.2}]line {i}", (t / 60.0) as u32, t % 60.0)).collect::<Vec<_>>().join("\n");
        serde_json::json!({ "trackName": title, "artistName": artist, "duration": seconds, "syncedLyrics": lrc, "plainLyrics": "line 0\n\n[Chorus]\nline 1" })
    }
    fn found(all: &[serde_json::Value]) -> Vec<Entry> {
        entries(&serde_json::Value::from(all.to_vec()).to_string())
    }
    const TIMES: [f64; 5] = [1.0, 10.0, 20.0, 50.0, 180.0];
    fn at(w: &Words) -> Vec<f64> {
        w.lines.iter().filter(|l| !l.text.is_empty()).map(|l| (l.at * 10.0).round() / 10.0).collect()
    }

    #[test]
    fn reads_what_people_write() {
        let two = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
        let song = two("The Quiet Hours", "Lanterns");
        for name in [
            "The Quiet Hours - Lanterns (slowed + reverb)",
            "The Quiet Hours — Lanterns [𝖘𝖑𝖔𝖜𝖊𝖉]",
            "The Quiet Hours -Lanterns super slowed",
            "The Quiet Hours // Lanterns ꜱʟᴏᴡᴇᴅ & reverb",
            "12. The Quiet Hours - Lanterns (Slowed Down To Perfection)",
            "The Quiet Hours ~ Lanterns |slowed+reverb|",
            "The Quiet Hours - Lanterns (slowed + rev",
        ] {
            assert_eq!(told(name), (song.clone(), Some(Pace::Slow), false), "{name}");
        }
        for name in [
            "The Quiet Hours - Lanterns (sped up)",
            "Nightcore - The Quiet Hours - Lanterns",
            "The Quiet Hours - Lanterns speed up tiktok version",
            "The Quiet Hours - Lanterns (bass boosted + sped up)",
        ] {
            assert_eq!(told(name), (song.clone(), Some(Pace::Fast), false), "{name}");
        }
        for name in
            ["The Quiet Hours - Lanterns (Ada Remix)", "The Quiet Hours - Lanterns phonk remix", "The Quiet Hours - Lanterns (ремикс 2024)", "The Quiet Hours - Lanterns [hardstyle bootleg] ft. Grace"]
        {
            assert_eq!(told(name), (song.clone(), None, true), "{name}");
        }
        assert_eq!(told("The Quiet Hours - Lanterns (slowed remix)"), (song.clone(), Some(Pace::Slow), false));
        for name in ["The Quiet Hours - Lanterns (Official Video) [4K]", "The Quiet Hours - Lanterns - Remastered 2011", "The Quiet Hours - Lanterns (prod. Ada).mp3"] {
            assert_eq!(told(name), (song.clone(), None, false), "{name}");
        }
        assert_eq!(told("The Quiet Hours - Video Games").0, two("The Quiet Hours", "Video Games"));
        assert_eq!(told("Slow Hands").0, ["Slow Hands"]);
        assert!(Tune::new("Lanterns (instrumental)", "x", 200.0).questions().is_empty());
        assert!(Tune::new("dark type beat", "x", 200.0).questions().is_empty());
        assert!(Tune::new("(slowed)", "", 200.0).questions().is_empty());
    }
    #[test]
    fn asks_properly() {
        let q = Tune::new("Ада & Я - Да (slowed)", "канал", 200.0).questions();
        assert_eq!(q[0], format!("https://lrclib.net/api/search?q={}", encode("ада да")));
        let q = Tune::new("Lanterns", "The Quiet Hours - Topic", 61.6).questions();
        assert_eq!(q[0], "https://lrclib.net/api/get?track_name=Lanterns&artist_name=The%20Quiet%20Hours&duration=62");
        assert!(q.iter().chain(&Tune::new("a - b - c - d (e remix)", "f", 99.0).questions()).count() <= 10);
    }
    #[test]
    fn a_slowed_song_has_the_words_of_the_song() {
        let song = entry("Lanterns", "The Quiet Hours", 200.0, &TIMES);
        for (name, uploader) in [
            ("The Quiet Hours - Lanterns (slowed + reverb)", "nobody"),
            ("lanterns - the quiet hours // slowed", "nobody"),
            ("Lanterns (slowed)", "The Quiet Hours"),
            ("the quiet hours lanterns slowed", "nobody"),
        ] {
            let w = Tune::new(name, uploader, 250.0).choose(&found(std::slice::from_ref(&song))).unwrap();
            assert!(w.timed, "{name}");
            assert_eq!(at(&w), [1.3, 12.5, 25.0, 62.5, 225.0], "{name}");
        }
        let w = Tune::new("The Quiet Hours - Lanterns (nightcore)", "", 160.0).choose(&found(std::slice::from_ref(&song))).unwrap();
        assert_eq!((w.timed, at(&w)[4]), (true, 144.0));
        // Slowed, but shorter: only a piece of it.
        assert!(!Tune::new("The Quiet Hours - Lanterns (slowed)", "", 60.0).choose(&found(&[song])).unwrap().timed);
    }
    #[test]
    fn times_that_were_only_copied_are_stretched() {
        let song = entry("Lanterns", "The Quiet Hours", 200.0, &TIMES);
        let tune = Tune::new("The Quiet Hours - Lanterns (slowed)", "", 250.0);
        let copied = tune.choose(&found(&[song.clone(), entry("Lanterns (Slowed)", "The Quiet Hours", 250.0, &TIMES)])).unwrap();
        assert_eq!(at(&copied)[4], 225.0);
        let own = tune.choose(&found(&[song, entry("Lanterns (Slowed)", "The Quiet Hours", 250.0, &[2.0, 13.0, 26.0, 63.0, 226.0])])).unwrap();
        assert_eq!(at(&own)[4], 226.0);
    }
    #[test]
    fn a_remix_has_the_words_but_not_the_times() {
        let song = entry("Lanterns", "The Quiet Hours", 200.0, &TIMES);
        let tune = Tune::new("The Quiet Hours - Lanterns (Ada Remix)", "Ada", 240.0);
        let w = tune.choose(&found(std::slice::from_ref(&song))).unwrap();
        assert_eq!((w.timed, w.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>()), (false, vec!["line 0", "line 1"]));
        let w = tune.choose(&found(&[song, entry("Lanterns (Ada Remix)", "The Quiet Hours", 241.0, &TIMES)])).unwrap();
        assert!(w.timed);
    }
    #[test]
    fn another_song_stays_away() {
        let all = found(&[entry("Lanterns", "Somebody Else", 200.0, &TIMES), entry("Lantern", "The Quiet Hours", 200.0, &TIMES)]);
        assert_eq!(Tune::new("The Quiet Hours - Lanterns", "nobody", 200.0).choose(&all), None);
        // A name that many have used says nothing.
        let many = found(&["A", "B", "C", "D"].map(|a| entry("Lanterns At Sea", a, 200.0, &TIMES)));
        assert_eq!(Tune::new("Lanterns At Sea", "nobody", 200.0).choose(&many), None);
        let one = found(&["Ada", "Ada, Grace", "Ada & Grace", "Somebody"].map(|a| entry("Lanterns At Sea", a, 200.0, &TIMES)));
        assert!(Tune::new("Lanterns At Sea (slowed)", "nobody", 240.0).choose(&one).unwrap().timed);
        assert_eq!(Tune::new("Love", "nobody", 200.0).choose(&found(&[entry("Love", "Ada", 200.0, &TIMES)])), None);
        for junk in ["", "[]", "{}", "[1]", "null", r#"{"message":"Failed","statusCode":404}"#] {
            assert_eq!(Tune::new("Lanterns", "x", 200.0).choose(&entries(junk)), None, "{junk}");
        }
    }
    #[test]
    fn names_in_another_alphabet() {
        let mut e = entry("Огни", "Tikhie Chasy", 200.0, &TIMES);
        assert_eq!(Tune::new("Огни", "Tikhie Chasy", 200.0).choose(&found(std::slice::from_ref(&e))), None);
        e["syncedLyrics"] = "[00:01.00]Ogni goriat vdali, i ia idu k tеbe".into();
        assert!(!Tune::new("Огни", "Tikhie Chasy", 200.0).choose(&found(std::slice::from_ref(&e))).is_some_and(|w| w.timed));
        e["syncedLyrics"] = "[00:01.00]Огни".into();
        let all = found(&[e]);
        assert!(Tune::new("Тихие Часы - Огни", "x", 200.0).choose(&all).unwrap().timed);
        assert_eq!(sound("Тихий"), sound("Тихи\u{438}\u{306}"));
        assert!(near(&sound("Фараон"), &sound("Pharaoh")) && !near(&sound("Ада"), &sound("Ады")) && !near(&sound("Фараон"), &sound("Фаворит")));
    }
    #[test]
    fn strange_names_do_no_harm() {
        let bits = ["(", ")", "[", "|", " - ", "12. ", "9", "é", "🖤", "slowed", " remix", "ft. ", "the ", "\u{306}", "и", "–", "𝖘", "//", " by ", ".mp3", "'", "x "];
        for a in bits {
            for b in bits {
                for c in bits {
                    let t = Tune::new(&format!("{a}{b}{c}"), &format!("{c}{a}"), 100.0);
                    assert!(t.questions().len() <= 7);
                    t.choose(&found(&[entry(&format!("{b}{c}"), a, 0.0, &TIMES)]));
                }
            }
        }
    }
    #[test]
    fn real_songs_with_misleading_names() {
        let near = |title: &str, artist: &str, seconds: f64, all: &[serde_json::Value]| Tune::new(title, artist, seconds).choose(&found(all)).map(|w| w.timed);
        for (title, artist) in
            [("Audio", "Ada"), ("Karaoke", "Ada"), ("Flip", "Ada"), ("Deep Cover", "Ada"), ("Slowed", "Ada"), ("Visage", "Visage"), ("Lanterns - Live at Sea", "Ada"), ("Lanterns - Radio Edit", "Ada")]
        {
            let t = Tune::new(title, artist, 200.0);
            assert!(t.told.pace.is_some() || t.questions()[0].contains("/get?"), "{title}");
            if t.told.pace.is_none() {
                assert_eq!(near(title, artist, 201.0, &[entry(title, artist, 200.0, &TIMES)]), Some(true), "{title}");
            }
        }
        assert_eq!(near("Visage", "nobody", 200.0, &[entry("Visage", "Visage", 200.0, &TIMES)]), None);
        assert_eq!(told("Little Mix - Lanterns (Official Video)"), (vec!["Little Mix".into(), "Lanterns".into()], None, false));
        assert!(Tune::new("Lanterns - Radio Edit", "Ada", 200.0).questions().iter().any(|q| q.ends_with("=lanterns%20ada")));
        assert_eq!(near("Lanterns - Radio Edit", "Ada", 200.0, &[entry("Lanterns", "Ada", 200.0, &TIMES)]), Some(true));
        // Another song from the same evening.
        assert_eq!(near("Lanterns - Live at Sea", "Ada", 200.0, &[entry("Harbour - Live at Sea", "Ada", 200.0, &TIMES)]), None);
        // Half of a name is another name.
        assert_eq!(near("Quiet Shore - Lanterns (slowed)", "x", 250.0, &[entry("Lanterns", "Quiet", 200.0, &TIMES)]), None);
        assert_eq!(near("lanterns - ada somebody slowed remix", "somebody", 250.0, &[entry("Lanterns", "Ada", 200.0, &TIMES)]), Some(true));
        assert_eq!(near("Lanterns At Sea", "Local Band", 120.0, &[entry("Lanterns At Sea", "Ada", 200.0, &TIMES), entry("Lanterns At Sea", "Ada", 201.0, &TIMES)]), None);
    }
    #[test]
    fn uploads_that_do_not_say_who_sings() {
        let near = |title: &str, artist: &str, seconds: f64, all: &[serde_json::Value]| Tune::new(title, artist, seconds).choose(&found(all)).map(|w| w.timed);
        let song = |artist: &str, seconds: f64| entry("Lanterns Over The Sea", artist, seconds, &TIMES);
        // The upload itself is known, but nobody has written its words down.
        let empty = serde_json::json!({ "trackName": "lanterns over the sea - slowed", "artistName": "uploader", "duration": 220.0, "plainLyrics": " ", "syncedLyrics": null });
        assert_eq!(near("lanterns over the sea - slowed", "uploader", 220.0, &[empty, song("Ada", 200.0), song("Ada", 201.0)]), Some(true));
        // Three have such a song, but only one of this length.
        let three = [song("Ada", 54.0), song("Ada", 61.0), song("Grace", 102.0), song("Grace", 102.0), song("Joan", 165.0)];
        assert_eq!(near("Lanterns over the sea", "uploader", 53.5, &three), Some(true));
        assert_eq!(near("Lanterns over the sea", "uploader", 130.0, &three), None);
        assert_eq!(near("Lanterns over the sea", "uploader", 100.0, &[song("Ada", 100.0), song("Grace", 101.0)]), None);
        // Of an unknown length, but by one singer: only the words.
        assert_eq!(near("Lanterns over the sea", "uploader", 130.0, &[song("Ada", 200.0), song("Ada", 201.0), song("Ada", 202.0)]), Some(false));
        // Found three times by three questions, but still only one.
        assert_eq!(near("Lanterns over the sea", "uploader", 130.0, &[song("Ada", 200.0), song("Ada", 200.0), song("Ada", 200.0)]), None);
        assert_eq!(near("Lanterns over the sea", "uploader", 60.0, &[song("Ada", 200.0), song("Ada", 201.0), song("Ada", 202.0)]), None);
        // Half of the name is in brackets, and there is more bass.
        let half = [entry("Lights (Out With The Sea)", "Ada", 186.0, &TIMES), entry("Lights", "Grace", 186.0, &TIMES), entry("Lights", "Joan", 186.0, &TIMES)];
        let t = Tune::new("Lights (Out With The Sea + Bass)", "uploader", 186.0);
        assert_eq!(t.choose(&found(&half)).map(|w| w.timed), Some(true));
        assert!(t.questions().iter().any(|q| q.ends_with("track_name=lights%20out%20with%20the%20sea")));
        assert_eq!(told("Lanterns (with Ada)").0, ["Lanterns"]);
        assert_eq!(told("Ada + Bassline - Lanterns").0, ["Ada + Bassline", "Lanterns"]);
    }
    #[test]
    fn a_concert_is_another_recording() {
        let song = found(&[entry("Lanterns", "Ada", 200.0, &TIMES)]);
        for name in ["Ada - Lanterns (Acoustic) (slowed)", "Ada - Lanterns (Live at Sea) (slowed)", "Ada - Lanterns (Demo) (slowed)", "Ada - Lanterns (Acoustic & Slowed)"] {
            assert!(!Tune::new(name, "x", 250.0).choose(&song).unwrap().timed, "{name}");
        }
        let both = found(&[entry("Lanterns", "Ada", 205.0, &TIMES), entry("Lanterns (Live at Sea)", "Ada", 201.0, &TIMES)]);
        assert!(!Tune::new("Ada - Lanterns", "x", 201.0).choose(&both).unwrap().timed);
        assert_eq!(told("Ada - Demo"), (vec!["Ada".into(), "Demo".into()], None, false));
    }
}
