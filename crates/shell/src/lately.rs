//! Whether Claude Code is at work. In an editor like VS Code it runs no status line, so nothing tells that its limits change; the
//! transcripts it writes do. Only their dates and the kinds of their last entries are looked at, never what was said.
use smooth_core::turns::{turn, Turn};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Whether a conversation in this folder of settings was written to in the last `time` seconds. This takes about a millisecond.
pub fn worked(home: &Path, time: i64) -> bool {
    let Some(since) = SystemTime::now().checked_sub(Duration::from_secs(time.max(0) as u64)) else { return false };
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten();
    // One folder for each project, with one file for each conversation.
    list(&home.join("projects")).flat_map(|d| list(&d.path())).any(|f| {
        let name = f.file_name();
        Path::new(&name).extension().is_some_and(|e| e == "jsonl") && f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t > since)
    })
}

/// Where the transcripts are, if there are any.
pub fn projects() -> Option<PathBuf> {
    Some(crate::install::claude_settings().parent()?.join("projects")).filter(|d| d.is_dir())
}

/// What the conversations of the last minutes are up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    pub works: bool,
    /// One of them has come to its answer since the last look.
    pub answered: bool,
}
/// A conversation that waits for so long waits for somebody, or its program is gone.
const PATIENCE: Duration = Duration::from_secs(600);

/// The helpers of a conversation write often. Nothing for so long, and they are through.
const HELPERS: Duration = Duration::from_secs(120);

#[derive(Clone, Copy)]
struct Talk {
    at: SystemTime,
    size: u64,
    turn: Option<Turn>,
    works: bool,
}
type Seen = HashMap<PathBuf, Talk>;
/// `anew`: what was going on before does not count, as nobody has looked for a while.
pub fn look(anew: bool) -> Work {
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if anew {
        *seen = None;
    }
    projects().map_or(Work::default(), |d| look_in(&d, seen.get_or_insert_default()))
}
fn look_in(projects: &Path, seen: &mut Seen) -> Work {
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten();
    let ago = |t| SystemTime::now().checked_sub(t).unwrap_or(SystemTime::UNIX_EPOCH);
    let (since, lately) = (ago(PATIENCE), ago(HELPERS));
    let (mut now, mut answered) = (Seen::new(), false);
    for f in list(projects).flat_map(|d| list(&d.path())) {
        let path = f.path();
        let Some((at, size)) = f.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { continue };
        if path.extension().is_none_or(|e| e != "jsonl") {
            continue;
        }
        let was = seen.get(&path).copied();
        // An old one can only have helpers that were seen before, or nobody has looked yet.
        if at <= since && was.is_none() && !seen.is_empty() {
            continue;
        }
        // They go on after it has handed over to them. Once it writes again, it has heard from them.
        let helped = last_written(&path.with_extension("")).is_some_and(|t| t > at && t > lately);
        if at <= since && !helped {
            continue;
        }
        let turn = match was {
            Some(w) if (w.at, w.size) == (at, size) => w.turn,
            // Something long was written after the last thing that tells: still what it was.
            _ => last_turn(&path).or(was.and_then(|w| w.turn)),
        };
        let works = helped || turn == Some(Turn::Works);
        answered |= !works && turn == Some(Turn::Done) && was.is_some_and(|w| w.works && w.at != at);
        now.insert(path, Talk { at, size, turn, works });
    }
    *seen = now;
    Work { works: seen.values().any(|t| t.works), answered }
}
/// When something was last written in this folder of helpers. They have folders of their own.
fn last_written(dir: &Path) -> Option<SystemTime> {
    let all = std::fs::read_dir(dir).ok()?.flatten();
    all.filter_map(|f| match f.file_type().ok()?.is_dir() {
        true => last_written(&f.path()),
        false => f.metadata().ok()?.modified().ok().filter(|_| f.path().extension().is_some_and(|e| e == "jsonl")),
    })
    .max()
}
/// They get large, so only the end is read, and more of it if that does not tell.
fn last_turn(path: &Path) -> Option<Turn> {
    [64 << 10, 1 << 20].into_iter().find_map(|most| {
        let mut f = std::fs::File::open(path).ok()?;
        let size = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(size.saturating_sub(most))).ok()?;
        let mut b = vec![];
        f.take(most).read_to_end(&mut b).ok()?;
        turn(&String::from_utf8_lossy(&b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_claude_is_at_work() {
        let dir = std::env::temp_dir().join(format!("smooth-work-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("C--work")).unwrap();
        let mut seen = Seen::new();
        assert_eq!(look_in(&dir, &mut seen), Work::default());
        let (a, b) = (dir.join("C--work").join("a.jsonl"), dir.join("C--work").join("b.jsonl"));
        let asked = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"x\"}}\n";
        let answer = "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"stop_reason\":\"end_turn\"}}\n";
        std::fs::write(&a, asked).unwrap();
        assert_eq!(look_in(&dir, &mut seen), Work { works: true, answered: false });
        // The entry that tells is far from the end.
        std::fs::write(&a, format!("{asked}{answer}{{\"type\":\"blob\",\"x\":\"{}\"}}\n", "x".repeat(200_000))).unwrap();
        assert_eq!(look_in(&dir, &mut seen), Work { works: false, answered: true });
        std::fs::write(&b, asked).unwrap();
        assert_eq!(look_in(&dir, &mut seen), Work { works: true, answered: false }, "another one");
        let aged = |f: &Path, s: u64| {
            let at = SystemTime::now() - Duration::from_secs(s);
            std::fs::File::options().write(true).open(f).unwrap().set_modified(at).unwrap();
        };
        aged(&b, 700);
        assert_eq!(look_in(&dir, &mut seen), Work::default(), "nobody is there any more, and nothing has been answered just now");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn its_helpers_are_at_work_too() {
        let dir = std::env::temp_dir().join(format!("smooth-helpers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let deep = dir.join("C--work").join("a").join("subagents").join("workflows");
        std::fs::create_dir_all(&deep).unwrap();
        let (a, helper) = (dir.join("C--work").join("a.jsonl"), deep.join("agent.jsonl"));
        let write = |f: &Path, text: &str, ago: u64| {
            std::fs::write(f, text).unwrap();
            let at = SystemTime::now() - Duration::from_secs(ago);
            std::fs::File::options().write(true).open(f).unwrap().set_modified(at).unwrap();
        };
        let asked = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"x\"}}\n";
        let answer = "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"stop_reason\":\"end_turn\"}}\n";
        let mut seen = Seen::new();
        write(&a, answer, 900);
        write(&helper, asked, 5);
        assert_eq!(look_in(&dir, &mut seen), Work { works: true, answered: false }, "it waits for them");
        write(&helper, asked, 100);
        assert!(look_in(&dir, &mut seen).works);
        write(&a, &format!("{answer}{asked}{answer}"), 2);
        assert_eq!(look_in(&dir, &mut seen), Work { works: false, answered: true }, "it has heard from them");
        assert_eq!(look_in(&dir, &mut seen), Work::default(), "that is told once");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sees_from_the_dates_that_claude_code_is_used() {
        let home = std::env::temp_dir().join(format!("smooth-lately-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert!(!worked(&home, 600), "it is not here");
        let project = home.join("projects").join("C--work");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("notes.txt"), "x").unwrap();
        assert!(!worked(&home, 600), "that is no conversation");
        let talk = project.join("a.jsonl");
        std::fs::write(&talk, "x").unwrap();
        assert!(worked(&home, 600));
        let old = SystemTime::now() - Duration::from_secs(700);
        std::fs::File::options().write(true).open(&talk).unwrap().set_modified(old).unwrap();
        assert!(!worked(&home, 600) && worked(&home, 900));
        let _ = std::fs::remove_dir_all(home);
    }
}
