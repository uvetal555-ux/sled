//! The words of a song, each line with the moment it is sung. [`crate::songs`] finds them.

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the beginning of the song.
    pub at: f64,
    /// Empty where only the music plays.
    pub text: String,
}

/// Music without words counts as a line of its own from this many seconds.
const BREAK: f64 = 4.0;
/// A song has fewer lines than this, and each of them is shorter.
const MOST: usize = 1000;
const LONGEST: usize = 300;
/// Words without times go by no faster than one line in so many seconds.
const HASTE: f64 = 1.5;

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

/// Words that nobody has given times to. They are spread over the song, longer lines for longer.
pub fn spread(text: &str, seconds: f64) -> Vec<Line> {
    let lines: Vec<String> = text.lines().map(|l| l.trim().chars().take(LONGEST).collect::<String>()).filter(|l| !l.is_empty() && !headline(l)).take(MOST).collect();
    let long = |l: &str| l.chars().count() as f64 + 12.0;
    let all: f64 = lines.iter().map(|l| long(l)).sum();
    // Songs begin and end with music.
    let (mut at, per) = (seconds * 0.06, seconds * 0.86 / all.max(1.0));
    let mut out = vec![];
    for l in lines {
        let time = (long(&l) * per).max(HASTE);
        out.push(Line { at: if out.is_empty() { 0.0 } else { at }, text: l });
        at += time;
    }
    out
}
/// `[Chorus]`: what somebody wrote between the words.
fn headline(l: &str) -> bool {
    l.starts_with('[') && l.ends_with(']')
}

/// The line that is being sung. Nothing before the first one.
pub fn current(lines: &[Line], now: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= now).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(at: f64, text: &str) -> Line {
        Line { at, text: text.into() }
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
    fn spreads_words_over_the_song() {
        let l = spread("[Verse]\nOne\n\n Two \nThree and quite a few words more", 200.0);
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["One", "Two", "Three and quite a few words more"]);
        assert!(l[0].at == 0.0 && l[1].at > 40.0 && l[2].at < 180.0 && l[1].at < l[2].at);
        assert_eq!(spread("[Chorus]\n", 200.0), []);
        // A short piece of a long song does not rush.
        assert!(spread(&"word\n".repeat(100), 30.0)[99].at > 140.0);
    }
}
