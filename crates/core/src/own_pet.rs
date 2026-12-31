//! Pictures of one's own in place of Snowball: files in a folder, called after what they show. Which one is on, and when the next
//! one comes if they move. Reading them is up to others.
use crate::pet::{Feel, Mood};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Face {
    Calm,
    Work,
    Music,
    Happy,
    Sleep,
    Worried,
    Scared,
    Empty,
}
impl Face {
    pub const ALL: [Face; 8] = [Face::Calm, Face::Work, Face::Music, Face::Happy, Face::Sleep, Face::Worried, Face::Scared, Face::Empty];
    /// What its file may be called: in English, Russian and Polish, with and without the marks that a keyboard may lack.
    fn names(self) -> &'static [&'static str] {
        match self {
            Face::Calm => &["calm", "покой", "spokój", "spokoj"],
            Face::Work => &["work", "работа", "praca"],
            Face::Music => &["music", "музыка", "muzyka"],
            Face::Happy => &["happy", "радость", "radość", "radosc"],
            Face::Sleep => &["sleep", "сон", "sen"],
            Face::Worried => &["worried", "волнение", "niepokój", "niepokoj"],
            Face::Scared => &["scared", "страх", "strach"],
            Face::Empty => &["empty", "пусто", "pusto"],
        }
    }
    /// The name in a language, for the note that explains them.
    pub fn name(self, language: &str) -> &'static str {
        self.names()[match language {
            "ru" => 1,
            "pl" => 2,
            _ => 0,
        }]
    }
    /// How long it stands still after it has moved once, in milliseconds. What goes on goes on without a rest.
    pub fn rest(self) -> u64 {
        match self {
            Face::Calm | Face::Empty => 4000,
            Face::Sleep => 10_000,
            _ => 0,
        }
    }
}

/// The kinds of files that are read. Only the first can move by itself.
const KINDS: [&str; 6] = ["gif", "png", "webp", "jpg", "jpeg", "bmp"];
/// How long each picture of a numbered row stays, in milliseconds.
pub const STEP: u32 = 100;
/// More pictures than this are thinned out.
pub const MOST: usize = 60;

/// What a file shows, and its number if it is one of a row: `work 2.png`, `work_02.png` or `work (2).png`.
fn read(file: &str) -> Option<(Face, bool, u32)> {
    let (name, kind) = file.rsplit_once('.')?;
    let kind = kind.to_lowercase();
    KINDS.contains(&kind.as_str()).then_some(())?;
    let mut name = name.trim().to_lowercase();
    // Windows hides the endings, so somebody who follows the note gets a second one.
    if let Some((n, _)) = name.rsplit_once('.').filter(|n| KINDS.contains(&n.1)) {
        name = n.trim_end().into();
    }
    // Files from a Mac have the marks apart from their letters.
    for (apart, one) in [("и\u{306}", "й"), ("o\u{301}", "ó"), ("s\u{301}", "ś"), ("c\u{301}", "ć")] {
        name = name.replace(apart, one);
    }
    let name = name.trim_end_matches(')');
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = name[word.len()..].parse().unwrap_or(0);
    let word = word.trim_end_matches([' ', '_', '-', '(']);
    Some((Face::ALL.into_iter().find(|f| f.names().contains(&word))?, kind == "gif", number))
}
/// Which files make up each face, in their order. One that moves by itself needs no others.
pub fn sort(files: &[String]) -> Vec<(Face, Vec<String>)> {
    let mut all: Vec<_> = files.iter().filter_map(|f| read(f).map(|r| (r, f))).collect();
    all.sort_by_key(|((face, gif, n), f)| (*face, !gif, *n, f.to_lowercase()));
    // The same picture in another kind of file or another language is no movement.
    all.dedup_by_key(|((face, gif, n), _)| (*face, *gif, *n));
    let mut out: Vec<(Face, Vec<String>)> = vec![];
    let mut done = false;
    for ((face, gif, _), f) in all {
        match out.last_mut().filter(|o| o.0 == face) {
            Some(_) if done => {}
            Some(o) => o.1.push(f.clone()),
            None => {
                out.push((face, vec![f.clone()]));
                done = gif;
            }
        }
    }
    out
}

/// Which of the faces there are goes with a mood, and which one would say all of it. What matters most comes first.
pub fn pick(m: &Mood, have: impl Fn(Face) -> bool) -> Option<(Face, Face)> {
    let wanted = [
        (m.feel == Feel::Spent, Face::Empty),
        (m.asleep, Face::Sleep),
        (m.cheer, Face::Happy),
        (m.feel >= Feel::Scared, Face::Scared),
        (m.feel >= Feel::Uneasy, Face::Worried),
        (m.works, Face::Work),
        (m.music, Face::Music),
        (true, Face::Calm),
    ];
    let mut wanted = wanted.into_iter().filter(|w| w.0).map(|w| w.1);
    let first = wanted.clone().next()?;
    // Without a calm one any other is better than none.
    let face = wanted.find(|f| have(*f)).or_else(|| Face::ALL.into_iter().find(|f| have(*f)))?;
    Some((face, first))
}

/// Which pictures of a long row stay, each with the time of those that go: `(which, milliseconds)`.
pub fn thin(times: &[u32]) -> Vec<(usize, u32)> {
    let n = times.len().min(MOST);
    (0..n).map(|i| (i * times.len() / n, (i + 1) * times.len() / n)).map(|(a, b)| (a, times[a..b].iter().sum())).collect()
}
/// How long a picture stays that says it stays for `ms`. Browsers take what is too fast to be meant for a tenth of a second.
pub fn stays(ms: u32) -> u32 {
    if ms < 20 {
        STEP
    } else {
        ms.min(10_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::Around;

    fn sorted(files: &[&str]) -> Vec<(Face, Vec<String>)> {
        sort(&files.iter().map(|f| f.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn files_are_called_after_what_they_show() {
        let is = |f: &str| read(f).map(|r| r.0);
        assert_eq!((is("calm.png"), is("Work.GIF"), is("Сон.png"), is("radość.webp")), (Some(Face::Calm), Some(Face::Work), Some(Face::Sleep), Some(Face::Happy)));
        assert_eq!((is("calm.png.png"), is("Покой.PNG.png"), is("поко\u{438}\u{306}.png"), is("calm.old.png")), (Some(Face::Calm), Some(Face::Calm), Some(Face::Calm), None));
        assert_eq!((is("calm.txt"), is("calm"), is("calmer.png"), is("12.png"), is(".png"), is("")), (None, None, None, None, None, None));
        for (i, f) in Face::ALL.into_iter().enumerate() {
            for l in ["en", "ru", "pl", "de"] {
                assert_eq!(is(&format!("{}.png", f.name(l))), Some(f), "{i} {l}");
            }
        }
    }
    #[test]
    fn numbered_ones_are_a_row() {
        let row = sorted(&["work 10.png", "work_2.png", "work (1).png", "calm.png", "work-03.png", "notes.txt"]);
        assert_eq!(row[0], (Face::Calm, vec!["calm.png".to_string()]));
        assert_eq!(row[1].1, ["work (1).png", "work_2.png", "work-03.png", "work 10.png"]);
        let gif = sorted(&["music 1.png", "music.gif", "music2.gif", "sleep.png"]);
        assert_eq!(gif, [(Face::Music, vec!["music.gif".to_string()]), (Face::Sleep, vec!["sleep.png".to_string()])]);
        assert_eq!(sorted(&["calm.png", "calm.jpg", "покой.png"]), [(Face::Calm, vec!["calm.jpg".to_string()])], "one of them, and it stands still");
        assert!(sorted(&["x 99999999999999999999.png"]).is_empty() && sorted(&["calm 99999999999999999999.png"]).len() == 1);
    }
    #[test]
    fn the_nearest_face_stands_in() {
        let at = |a: Around, have: &[Face]| pick(&Mood::new(a), |f| have.contains(&f)).map(|(f, first)| (f, f == first));
        let (a, all) = (Around::default(), Face::ALL);
        assert_eq!(at(a, &all), Some((Face::Calm, true)));
        assert_eq!(at(Around { works: true, music: true, ..a }, &all), Some((Face::Work, true)));
        assert_eq!(at(Around { used: 95.0, works: true, ..a }, &all), Some((Face::Scared, true)));
        assert_eq!(at(Around { used: 95.0, works: true, ..a }, &[Face::Calm, Face::Work, Face::Worried]), Some((Face::Worried, false)));
        assert_eq!(at(Around { used: 95.0, works: true, ..a }, &[Face::Calm, Face::Work]), Some((Face::Work, false)));
        assert_eq!(at(Around { away: true, ..a }, &[Face::Calm]), Some((Face::Calm, false)));
        assert_eq!(at(a, &[Face::Scared]), Some((Face::Scared, false)), "better than none");
        assert_eq!(at(a, &[]), None);
        // One that stands in rests as the mood does.
        let first = |a: Around| pick(&Mood::new(a), |f| f == Face::Worried).unwrap().1;
        assert_eq!((first(a), first(Around { away: true, used: 85.0, ..a })), (Face::Calm, Face::Sleep));
    }
    #[test]
    fn a_long_row_keeps_its_time() {
        assert_eq!(thin(&[50, 70]), [(0, 50), (1, 70)]);
        let long = thin(&[10; 150]);
        assert_eq!((long.len(), long[0].0, long.iter().map(|t| t.1).sum::<u32>()), (MOST, 0, 1500));
        assert!(thin(&[]).is_empty() && long.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!((stays(0), stays(10), stays(40), stays(1_000_000)), (STEP, STEP, 40, 10_000));
    }
}
