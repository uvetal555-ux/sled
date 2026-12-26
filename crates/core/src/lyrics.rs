//! The words of a song, each line with the moment it is sung. They come from lrclib.net, which anybody can ask.
use crate::search::encode;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the beginning of the song.
    pub at: f64,
    /// Empty where only the music plays.
    pub text: String,
}

/// Music without words counts as a line of its own from this many seconds.
const BREAK: f64 = 4.0;
/// Two recordings of a song that differ by more than this are not the same one, and the words would come too early or
/// too late.
const APART: f64 = 3.0;
/// A song has fewer lines than this, and each of them is shorter.
const MOST: usize = 1000;
const LONGEST: usize = 300;

/// `[mm:ss.xx]`, or something else in brackets.
fn time(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    let s = s.replacen(':', ".", 1);
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let t = m.parse::<u32>().ok()? as f64 * 60.0 + s.parse::<f64>().ok().filter(|_| digits(&s))?;
    Some(t)
}

/// The LRC format. A line may be sung several times and then begins with several times.
pub fn parse(lrc: &str) -> Vec<Line> {
    let mut all: Vec<Line> = vec![];
    let mut early = 0.0;
    for l in lrc.lines() {
        let (mut rest, mut times) = (l.trim(), vec![]);
        while let Some((tag, more)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match time(tag) {
                Some(t) => times.push(t),
                None => {
                    if let Some(ms) = tag.strip_prefix("offset:").and_then(|v| v.trim().parse::<f64>().ok()) {
                        early = ms / 1000.0;
                    }
                    // Words in brackets are words, unless nothing was sung yet.
                    if !times.is_empty() {
                        break;
                    }
                }
            }
            rest = more.trim_start();
        }
        let text: String = rest.trim().trim_matches('♪').trim().chars().take(LONGEST).collect();
        all.extend(times.into_iter().map(|at| Line { at, text: text.clone() }));
        if all.len() > MOST {
            return vec![];
        }
    }
    for l in &mut all {
        l.at = (l.at - early).max(0.0);
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    breaks(all)
}

/// Keep silence where it is long enough to be noticed, the beginning included.
fn breaks(all: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    if all.iter().all(|l| l.text.is_empty()) {
        return out;
    }
    if all[0].at >= BREAK {
        out.push(Line { at: 0.0, text: String::new() });
    }
    for (i, l) in all.iter().enumerate() {
        let silent = l.text.is_empty();
        let next = all[i + 1..].iter().find(|n| !n.text.is_empty());
        let long = next.is_some_and(|n| n.at - l.at >= BREAK) && out.last().is_none_or(|o| !o.text.is_empty());
        if !silent || long {
            out.push(l.clone());
        }
    }
    out
}

/// The line that is being sung. Nothing before the first one.
pub fn current(lines: &[Line], now: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= now).checked_sub(1)
}

/// What players and video sites add to the name of a song.
fn extra(s: &str) -> bool {
    const WORDS: [&str; 17] = ["official", "video", "audio", "lyric", "visuali", "remaster", "version", "edit", "feat", "ft.", "prod", "explicit", "клип", "премьера", "текст", "hd", "4k"];
    let s = s.to_lowercase();
    s.split(|c: char| !c.is_alphanumeric() && c != '.').any(|t| WORDS.iter().any(|w| t.starts_with(w)))
}
/// The same without brackets, after a dash. A song may be called "Video Games", so the last word decides.
fn extra_end(s: &str) -> bool {
    s.split_whitespace().rfind(|w| !w.bytes().all(|b| b.is_ascii_digit())).is_some_and(extra)
}
fn plain_title(t: &str) -> String {
    let mut out = t.to_string();
    for (a, b) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(i) = out[from..].find(a).map(|i| i + from) {
            let Some(j) = out[i..].find(b).map(|j| i + j) else { break };
            if extra(&out[i..j]) {
                out.replace_range(i..=j, "");
            } else {
                from = j + 1;
            }
        }
    }
    while let Some((name, _)) = out.rsplit_once(" - ").filter(|(_, r)| extra_end(r)) {
        out = name.to_string();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn plain_artist(a: &str) -> String {
    a.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string()
}

/// Titles and artists worth asking for, the most likely first. A video is often called "Artist - Song".
pub fn names(title: &str, artist: &str) -> Vec<(String, String)> {
    let (t, a) = (plain_title(title), plain_artist(artist));
    let mut out = vec![];
    let split = [" - ", " – ", " — "].iter().find_map(|d| t.split_once(d));
    if let Some((who, song)) = split {
        out.push((song.trim().to_string(), who.trim().to_string()));
    }
    out.push((t.clone(), a.clone()));
    if let Some((first, _)) = a.split_once([',', '&', ';']) {
        out.push((t.clone(), first.trim().to_string()));
    }
    out.retain(|(t, a)| !t.is_empty() && !a.is_empty());
    out.dedup();
    out
}

pub fn exact((title, artist): &(String, String), seconds: f64) -> String {
    format!("https://lrclib.net/api/get?track_name={}&artist_name={}&duration={}", encode(title), encode(artist), seconds.round())
}
pub fn similar((title, artist): &(String, String)) -> String {
    format!("https://lrclib.net/api/search?track_name={}&artist_name={}", encode(title), encode(artist))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Entry {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    synced_lyrics: Option<String>,
}

/// Do these two mean the same? One of them may say more than the other.
fn alike(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.to_lowercase().replace('ё', "е").chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (a, b) = (bare(a), bare(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// The words of this very recording from an answer with one entry or with many. Empty when there are none.
pub fn choose(json: &str, (title, artist): &(String, String), seconds: f64) -> Vec<Line> {
    let list = serde_json::from_str::<Vec<Entry>>(json).or_else(|_| serde_json::from_str::<Entry>(json).map(|e| vec![e])).unwrap_or_default();
    let off = |e: &Entry| (e.duration.unwrap_or(f64::MAX) - seconds).abs();
    let same = |a: &Option<String>, b: &str| a.as_deref().is_some_and(|a| alike(a, b));
    let mut fit: Vec<&Entry> = list.iter().filter(|e| off(e) <= APART && same(&e.track_name, title) && same(&e.artist_name, artist)).collect();
    fit.sort_by(|a, b| off(a).total_cmp(&off(b)));
    fit.into_iter().filter_map(|e| e.synced_lyrics.as_deref()).map(parse).find(|l| !l.is_empty()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(at: f64, text: &str) -> Line {
        Line { at, text: text.into() }
    }
    fn name(t: &str, a: &str) -> (String, String) {
        (t.into(), a.into())
    }

    #[test]
    fn reads_times() {
        let l = parse("[ar:Somebody]\n[length: 03:20]\n[00:01.50]One\n[00:03.00] Two \r\n[01:02:25]Three\nno time\n[00:x]no");
        assert_eq!(l, [line(1.5, "One"), line(3.0, "Two"), line(62.25, "Three")]);
        assert_eq!(parse("[00:05.00][00:01.00]Again\n[00:02.00][Both] sing"), [line(1.0, "Again"), line(2.0, "[Both] sing"), line(5.0, "Again")]);
        assert_eq!(parse("[offset:+500]\n[00:01.00]Early\n[00:00.20]First"), [line(0.0, "First"), line(0.5, "Early")]);
        for junk in ["", "[", "[]", "[00:", "]00:01[", "[-1:00]a", "[00:-5]a", "[99999999999:00]a", "[00:nan]a", "[00:1e9]a", "[00:01]"] {
            assert_eq!(parse(junk), [], "{junk}");
        }
    }
    #[test]
    fn long_silence_is_a_line() {
        let l = parse("[00:10.00]One\n[00:12.00]\n[00:13.00]Two\n[00:15.00]\n[00:16.00]♪\n[00:30.00]Three\n[00:33.00]");
        assert_eq!(l, [line(0.0, ""), line(10.0, "One"), line(13.0, "Two"), line(15.0, ""), line(30.0, "Three")]);
    }
    #[test]
    fn finds_the_line() {
        let l = [line(1.0, "a"), line(2.0, "b")];
        assert_eq!([0.5, 1.0, 1.9, 2.0, 99.0].map(|t| current(&l, t)), [None, Some(0), Some(0), Some(1), Some(1)]);
        assert_eq!(current(&[], 5.0), None);
    }
    #[test]
    fn names_without_what_sites_add() {
        assert_eq!(names("Lanterns (Official Video) [4K]", "The Quiet Hours - Topic"), [name("Lanterns", "The Quiet Hours")]);
        assert_eq!(names("Lanterns - Remastered 2011", "The Quiet Hours"), [name("Lanterns", "The Quiet Hours")]);
        assert_eq!(names("The Quiet Hours - Lanterns (Lyrics)", "Some Channel")[0], name("Lanterns", "The Quiet Hours"));
        assert_eq!(names("Lanterns (Again)", "Ada, Grace"), [name("Lanterns (Again)", "Ada, Grace"), name("Lanterns (Again)", "Ada")]);
        assert_eq!(names("The Quiet Hours - Lanterns - 2011 Remaster", "x")[0], name("Lanterns", "The Quiet Hours"));
        assert_eq!(names("The Quiet Hours - Video Lanterns", "x")[0], name("Video Lanterns", "The Quiet Hours"));
        assert_eq!(names("The Quiet Hours - Meditation (Meditation)", "x")[0], name("Meditation (Meditation)", "The Quiet Hours"));
        assert_eq!(names("Lanterns", ""), []);
        assert_eq!(names("(", "x"), [name("(", "x")]);
    }
    #[test]
    fn asks_properly() {
        assert_eq!(exact(&name("Да & нет", "A/B"), 61.6), "https://lrclib.net/api/get?track_name=%D0%94%D0%B0%20%26%20%D0%BD%D0%B5%D1%82&artist_name=A%2FB&duration=62");
    }
    #[test]
    fn takes_only_the_same_recording() {
        let e =
            |t: &str, a: &str, d: f64, s: &str| serde_json::json!({ "trackName": t, "artistName": a, "duration": d, "syncedLyrics": if s.is_empty() { None } else { Some(format!("[00:01.00]{s}")) } });
        let all = serde_json::json!([
            e("Lanterns", "Quiet Hours", 200.0, ""),
            e("Lanterns", "Quiet Hours", 230.0, "live"),
            e("Lanterns", "Somebody Else", 200.0, "cover"),
            e("Lanterns", "The Quiet Hours", 202.0, "near"),
            e("Lanterns", "Quiet Hours", 201.0, "nearest"),
        ])
        .to_string();
        let song = name("Lanterns", "The Quiet Hours");
        assert_eq!(choose(&all, &song, 200.0)[0].text, "nearest");
        assert_eq!(choose(&all, &song, 260.0), []);
        assert_eq!(choose(&e("lanterns", "quiet hours", 200.0, "one").to_string(), &song, 200.0)[0].text, "one");
        for junk in ["", "[]", "{}", "[1]", "null", r#"{"message":"Failed","statusCode":404}"#] {
            assert_eq!(choose(junk, &song, 200.0), [], "{junk}");
        }
    }
}
