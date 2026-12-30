//! The lists Windows keeps for each app: what was last opened with it, and what the program offers to do.
use crate::date::Date;
use crate::i18n::{capital, month_year, tr, weekday};
use crate::ours::dates;

/// Something to open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub title: String,
    pub target: String,
    pub args: String,
    pub dir: String,
    /// The file with its picture, and which one in there.
    pub icon: (String, i32),
    /// A document, to be opened with the app it is listed under.
    pub file: bool,
    /// A glyph instead of a picture.
    pub sign: Option<char>,
}
impl Offer {
    /// Ends the program, which nobody needs from a program that is closed, nor by accident from one that is open.
    pub fn ends(&self) -> bool {
        let words = self.args.split_whitespace().chain(self.target.rsplit('/').next());
        words.map(|w| w.trim_start_matches(['-', '/']).to_lowercase()).any(|w| ["quit", "exit", "shutdown"].iter().any(|e| w.starts_with(e)))
    }
}
/// A game that was played on this computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub id: String,
    pub name: String,
    /// When it was last started, in local time.
    pub at: i64,
    /// A wide picture of it.
    pub cover: Option<String>,
}
/// Played today, yesterday, one day of the last week, or on a date.
pub fn day(at: i64, today: Date) -> String {
    let d = Date::of(at);
    match today.days() - d.days() {
        ..=0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        2..=6 => capital(weekday(d.weekday())),
        n if n < 300 => dates(d, d),
        _ => month_year(d),
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    pub games: Vec<Game>,
    /// Newest first.
    pub recent: Vec<Offer>,
    pub tasks: Vec<Offer>,
    /// The program that is heard, and whether it is silenced.
    pub sound: Option<(String, bool)>,
    /// The programs that are listening, and whether their microphone is off.
    pub microphone: Option<(Vec<String>, bool)>,
}
impl Offers {
    pub fn is_empty(&self) -> bool {
        self.games.is_empty() && self.recent.is_empty() && self.tasks.is_empty() && self.sound.is_none() && self.microphone.is_none()
    }
    /// Unless it is there already.
    pub fn add_recent(&mut self, j: Offer) {
        if !self.recent.iter().any(|r| r.target.eq_ignore_ascii_case(&j.target) && r.args == j.args) {
            self.recent.push(j);
        }
    }
}

/// The settings of Prism Launcher and of its instances.
pub mod prism {
    /// The value of the first line with this name.
    pub fn value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
        text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == name)).map(|(_, v)| v.trim().trim_matches('"'))
    }
}

/// The file with the list of an app is named after a checksum of its id.
pub fn file_name(id: &str) -> String {
    let sum = id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes).fold(u64::MAX, |h, b| {
        let mut x = (h ^ b as u64) & 0xff;
        for _ in 0..8 {
            x = if x & 1 == 1 { (x >> 1) ^ 0x92C6_4265_D321_39A4 } else { x >> 1 };
        }
        x ^ (h >> 8)
    });
    format!("{sum:x}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    /// A group with a name the program chose.
    Own,
    Tasks,
}
/// Goes through such a file. The shortcuts in it are read by Windows, which also says where they end.
pub struct Reader<'a> {
    b: &'a [u8],
    left: u32,
}
const LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
const END: u32 = 0xBABF_FBAB;
impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        let mut r = Reader { b, left: 0 };
        // The version, the number of sections, and something always 0.
        if let (Some(2), Some(n), Some(_)) = (r.number(), r.number(), r.number()) {
            r.left = n;
        }
        r
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.b.split_at_checked(n)?;
        self.b = b;
        Some(a)
    }
    fn number(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    /// The next one with shortcuts in it, and how many.
    pub fn section(&mut self) -> Option<(Section, u32)> {
        while self.left > 0 {
            self.left -= 1;
            let kind = match self.number()? {
                0 => {
                    let n = self.take(2)?;
                    self.take(u16::from_le_bytes([n[0], n[1]]) as usize * 2)?;
                    Section::Own
                }
                // Only says that the list of Windows goes here.
                1 => {
                    self.number()?;
                    self.end().then_some(())?;
                    continue;
                }
                2 => Section::Tasks,
                _ => return None,
            };
            return Some((kind, self.number()?));
        }
        None
    }
    /// The bytes from the next shortcut on.
    pub fn link(&mut self) -> Option<&'a [u8]> {
        (self.take(16)? == LINK).then_some(self.b)
    }
    pub fn skip(&mut self, n: usize) {
        self.b = self.b.get(n..).unwrap_or_default();
    }
    /// Whether the section ends here, as it should.
    pub fn end(&mut self) -> bool {
        self.number() == Some(END)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_settings_of_prism() {
        let cfg = "[General]\r\nname=All the Mods\r\nlastLaunchTime=1766000000000\r\nnotes=a=b\r\n";
        assert_eq!(prism::value(cfg, "name"), Some("All the Mods"));
        assert_eq!((prism::value(cfg, "notes"), prism::value(cfg, "last")), (Some("a=b"), None));
    }

    #[test]
    fn finds_the_file_of_an_app() {
        assert_eq!(file_name("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        assert_eq!(file_name("microsoft.windows.explorer"), "f01b4d95cf55d32a");
        assert_eq!(file_name("Chrome"), "5d696d521de238c3");
    }
    #[test]
    fn goes_through_the_sections() {
        let mut b = vec![];
        let n = |b: &mut Vec<u8>, n: u32| b.extend(n.to_le_bytes());
        for x in [2, 3, 0, 1, 2, END, 0] {
            n(&mut b, x);
        }
        b.extend([2, 0, b'A', 0, b'b', 0]);
        n(&mut b, 1);
        b.extend(LINK);
        b.extend(b"link!");
        for x in [END, 2, 0, END] {
            n(&mut b, x);
        }
        let mut r = Reader::new(&b);
        assert_eq!(r.section(), Some((Section::Own, 1)));
        assert!(r.link().unwrap().starts_with(b"link!"));
        r.skip(5);
        assert!(r.end());
        assert_eq!(r.section(), Some((Section::Tasks, 0)));
        assert!(r.end() && r.section().is_none());
        // Cut anywhere, it only ends sooner.
        for i in 0..b.len() {
            let mut r = Reader::new(&b[..i]);
            while r.section().is_some() && r.link().is_some() {
                r.skip(5);
                r.end();
            }
        }
        assert!(Reader::new(&[0xff; 64]).section().is_none());
    }
    #[test]
    fn a_way_out_is_no_offer() {
        let one = |t: &str, a: &str| Offer { target: t.into(), args: a.into(), ..Default::default() }.ends();
        assert!(one(r"C:\Telegram.exe", "-quit") && one("steam://exit", "") && one("a.exe", "--profile x /Exit") && one("steam.exe", "-exitsteam"));
        assert!(!one(r"C:\exit\chrome.exe", "--new-window") && !one(r"C:\quit.exe", ""));
    }
    #[test]
    fn nothing_twice() {
        let mut j = Offers::default();
        let one = |t: &str, a: &str| Offer { target: t.into(), args: a.into(), ..Default::default() };
        for (t, a) in [(r"C:\a", ""), (r"c:\A", ""), (r"C:\a", "x")] {
            j.add_recent(one(t, a));
        }
        assert_eq!(j.recent.len(), 2);
    }
}
