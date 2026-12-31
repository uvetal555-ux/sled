//! The pictures of one's own that stand in for Snowball: files in a folder next to the settings. They stay on this computer.
use smooth_compose::painter::Bitmap;
use smooth_core::i18n::{language_code, tr};
use smooth_core::own_pet::{self as own, Face};
use smooth_core::pet::Mood;
use smooth_platform::image::{self, Pixels};
use smooth_platform::util;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The longer side of a picture in memory. That is enough for a bar at three times the size.
const SIDE: u32 = 96;
/// A larger file is no small animation.
const LARGEST: u64 = 32 << 20;

/// What was read, on its way between the threads.
pub type Read = Vec<(Face, Vec<(Pixels, u32)>)>;

/// One face: its pictures, and how long each stays.
pub struct Strip {
    pub face: Face,
    pub frames: Vec<(Rc<Bitmap>, u32)>,
}
impl Strip {
    pub fn moves(&self) -> bool {
        self.frames.len() > 1
    }
    /// How long the picture `n` stays. After the last one the first may rest for a while, as goes with what is `wanted`.
    pub fn time(&self, n: usize, wanted: Face) -> u64 {
        self.frames.get(n).map_or(0, |f| f.1 as u64) + if n == 0 { wanted.rest() } else { 0 }
    }
}
pub struct Own(Vec<Strip>);
impl Own {
    pub fn new(all: Read) -> Option<Rc<Own>> {
        let strip = |(face, frames): (Face, Vec<(Pixels, u32)>)| Strip { face, frames: frames.into_iter().map(|(p, t)| (Bitmap::new(p.w, p.h, p.bgra), t)).collect() };
        let all: Vec<_> = all.into_iter().map(strip).filter(|s| !s.frames.is_empty()).collect();
        (!all.is_empty()).then(|| Rc::new(Own(all)))
    }
    /// What goes with a mood, and the face that would say all of it.
    pub fn pick(&self, m: &Mood) -> (&Strip, Face) {
        let of = |f: Face| self.0.iter().find(|s| s.face == f);
        let (face, wanted) = own::pick(m, |f| of(f).is_some()).unwrap_or((self.0[0].face, Face::Calm));
        (of(face).unwrap_or(&self.0[0]), wanted)
    }
    pub fn faces(&self) -> impl Iterator<Item = Face> + '_ {
        self.0.iter().map(|s| s.face)
    }
}

pub fn folder() -> PathBuf {
    util::data_dir().join("pet")
}
/// Read what is there. This takes a while.
pub fn read(dir: &Path) -> Read {
    let files: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).collect();
    let small = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
    let face = |(face, names): (Face, Vec<String>)| {
        let paths: Vec<_> = names.iter().map(|n| dir.join(n)).filter(|p| small(p)).collect();
        let frames = match &paths[..] {
            [one] => image::frames(one, SIDE, own::thin, own::stays).unwrap_or_default(),
            row => own::thin(&vec![own::STEP; row.len()]).into_iter().filter_map(|(i, t)| Some((image::load(row[i].to_str()?, SIDE).ok()?, t))).collect(),
        };
        (face, frames)
    };
    own::sort(&files).into_iter().map(face).filter(|f| !f.1.is_empty()).collect()
}
/// Make the folder with a note in it that says what the files are called, unless there is one.
pub fn prepare(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let note = dir.join(format!("{}.txt", tr("How to name the pictures")));
    if note.exists() {
        return Ok(());
    }
    let says = |f: Face| match f {
        Face::Calm => tr("nothing special goes on; the only one that is needed"),
        Face::Work => tr("Claude is at work"),
        Face::Music => tr("music is playing"),
        Face::Happy => tr("Claude is done, or a limit is back"),
        Face::Sleep => tr("nobody is at the computer"),
        Face::Worried => tr("little is left of the limit"),
        Face::Scared => tr("hardly anything is left"),
        Face::Empty => tr("the limit is used up"),
    };
    let list: String = Face::ALL.into_iter().map(|f| format!("{}.png — {}\r\n", f.name(language_code()), says(f))).collect();
    let more = tr("PNG with a transparent background looks best, GIF moves by itself. You can also number the pictures of a movement, ten a second: {}").replace("{}", &{
        let w = Face::Work.name(language_code());
        format!("{w} 1.png, {w} 2.png, {w} 3.png")
    });
    // With a mark at the start every editor knows how it is written.
    std::fs::write(note, format!("\u{feff}{list}\r\n{more}\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_somebody_puts_there() {
        let dir = std::env::temp_dir().join(format!("smooth-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read(&dir).is_empty(), "there is no folder");
        prepare(&dir).unwrap();
        prepare(&dir).unwrap();
        assert!(read(&dir).is_empty(), "the note is no picture");
        let dot = |w, h| Pixels { w, h, bgra: vec![255; (w * h * 4) as usize] };
        for (name, w) in [("calm.png", 200), ("work 1.png", 20), ("work 2.png", 20)] {
            image::save_png(&dir.join(name), &dot(w, 10)).unwrap();
        }
        std::fs::write(dir.join("sleep.png"), "half a pict").unwrap();
        let all = read(&dir);
        assert_eq!(all.iter().map(|f| (f.0, f.1.len(), f.1[0].0.w)).collect::<Vec<_>>(), [(Face::Calm, 1, SIDE), (Face::Work, 2, 20)]);
        let own = Own::new(all).unwrap();
        let (s, wanted) = own.pick(&Mood { works: true, ..Default::default() });
        assert!(s.moves() && s.face == wanted && s.time(0, wanted) == 100 && s.time(0, Face::Calm) > 4000);
        assert!(Own::new(vec![]).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
