//! When is a program done with something that takes long? Nobody announces that, so it is worked out: from the progress a
//! program shows on its button, from whether it still runs, and from how hard it and its helpers work.
use std::collections::{HashMap, HashSet};

/// What one process has done since it started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pid: u32,
    /// Together with the number it is never used twice.
    pub started: u64,
    pub parent: u32,
    pub name: String,
    /// Seconds of work of one processor core.
    pub worked: f64,
    /// Bytes read and written.
    pub moved: u64,
}
/// The progress on the button of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    /// Per cent.
    Going(u8),
    /// At work, but it does not say how far.
    Endless,
    Paused,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// The progress it showed is complete.
    Done,
    /// It has worked and is quiet now, which is only a good guess.
    Quiet,
    Failed,
    /// It is gone, with all its helpers.
    Closed,
}

/// Processor cores and bytes a second from which on it is at work. Programs that only sit there stay below.
const CORES: f64 = 0.12;
const BYTES: f64 = 600_000.0;
/// It counts as work only after so many seconds, and as over after so many without any.
const ENOUGH: f64 = 5.0;
const SILENCE: f64 = 20.0;
/// Progress can go away for a moment between two files.
const PAUSE: f64 = 4.0;
/// Progress that goes away earlier than at so many per cent does not mean the end: the rest may take nobody knows how long.
const NEARLY: u8 = 90;
/// After a longer gap the computer has slept, and what was counted meanwhile says nothing.
const GAP: f64 = 15.0;
/// The installer of Windows works in a process that nobody of the family has started.
const INSTALLER: &str = "msiexec.exe";
/// Has started nearly everything there is.
pub const EXPLORER: &str = "explorer.exe";

/// Somebody wants to know when a program is done.
#[derive(Clone, Debug, Default)]
pub struct Wait {
    family: HashMap<(u32, u64), (f64, u64)>,
    begun: bool,
    /// Seconds at work, and what that was on average.
    busy: f64,
    cores: f64,
    bytes: f64,
    quiet: f64,
    /// It has shown progress: how far that was, and for how long there is none now.
    bar: Option<(u8, f64)>,
}
impl Wait {
    /// Whether it knows any process to look at.
    pub fn knows(&self) -> bool {
        self.begun
    }
    /// `roots`: the processes its windows belong to. `secs`: since the last time.
    pub fn step(&mut self, all: &[Process], roots: &HashSet<u32>, bar: Option<Bar>, secs: f64) -> Option<End> {
        self.grow(all, roots);
        let mut cores = 0.0;
        let mut bytes = 0.0;
        let mut now = HashMap::new();
        for p in all {
            let key = (p.pid, p.started);
            if let Some(was) = self.family.get(&key) {
                cores += (p.worked - was.0).max(0.0);
                bytes += p.moved.saturating_sub(was.1) as f64;
                now.insert(key, (p.worked, p.moved));
            }
        }
        self.family = now;
        let first = !std::mem::replace(&mut self.begun, true);
        match bar {
            Some(Bar::Failed) => return Some(End::Failed),
            // Some leave it at the end when they are done, and others while they still write everything down.
            Some(Bar::Going(100..)) => {
                let still = !first && secs > 0.0 && (cores / secs >= CORES || bytes / secs >= BYTES);
                self.bar = Some((100, if still { 0.0 } else { self.bar.map_or(0.0, |b| b.1) }));
            }
            Some(b) => {
                let far = match b {
                    Bar::Going(p) => p,
                    // It ends without a number, too.
                    Bar::Endless => 100,
                    _ => self.bar.map_or(0, |b| b.0),
                };
                self.bar = Some((far, 0.0));
                // Whoever says how far it is has begun.
                (self.busy, self.quiet) = (self.busy.max(ENOUGH), 0.0);
                return None;
            }
            None => {}
        }
        if self.family.is_empty() {
            return Some(if self.bar.is_some_and(|b| b.0 >= NEARLY) { End::Done } else { End::Closed });
        }
        if first || secs <= 0.0 || secs > GAP {
            return None;
        }
        if let Some((NEARLY.., gone)) = &mut self.bar {
            *gone += secs;
            return (*gone >= PAUSE).then_some(End::Done);
        }
        self.load(cores / secs, bytes / secs, secs)
    }
    /// Helpers started since then belong to it as well, also when whoever started them has left.
    fn grow(&mut self, all: &[Process], roots: &HashSet<u32>) {
        let mine = |f: &HashMap<(u32, u64), (f64, u64)>, p: &Process| f.contains_key(&(p.pid, p.started));
        let begun = self.begun;
        let mut new: Vec<&Process> = all.iter().filter(|p| roots.contains(&p.pid) && !mine(&self.family, p)).collect();
        // Those that worked before anybody asked have to be there first, to be compared with.
        loop {
            for p in new.drain(..) {
                // A helper that came in the meantime has done all its work since then.
                let was = if begun && !roots.contains(&p.pid) { (0.0, 0) } else { (p.worked, p.moved) };
                self.family.insert((p.pid, p.started), was);
            }
            let installs = all.iter().any(|p| p.name.eq_ignore_ascii_case(INSTALLER) && mine(&self.family, p));
            new.extend(all.iter().filter(|p| !mine(&self.family, p)).filter(|p| {
                let child = self.family.keys().any(|k| k.0 == p.parent && k.1 <= p.started) && !all.iter().any(|o| o.pid == p.parent && o.name.eq_ignore_ascii_case(EXPLORER));
                child || installs && p.name.eq_ignore_ascii_case(INSTALLER)
            }));
            if new.is_empty() {
                return;
            }
        }
    }
    fn load(&mut self, cores: f64, bytes: f64, secs: f64) -> Option<End> {
        // Next to real work, what a program does while it waits for somebody can be more than usual.
        let enough = (self.cores * 0.1).clamp(CORES, 0.5);
        let many = (self.bytes * 0.02).clamp(BYTES, 4.0 * BYTES);
        if cores >= enough || bytes >= many {
            self.busy += secs;
            let share = secs / self.busy.min(60.0);
            self.cores += (cores - self.cores) * share;
            self.bytes += (bytes - self.bytes) * share;
            // A short stir does not mean that it goes on.
            self.quiet = (self.quiet - secs * 3.0).max(0.0);
        } else if self.busy >= ENOUGH {
            self.quiet += secs;
        }
        (self.quiet >= SILENCE).then_some(End::Quiet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn process(pid: u32, parent: u32, name: &str) -> Process {
        Process { pid, started: pid as u64, parent, name: name.into(), ..Default::default() }
    }
    struct Bench {
        wait: Wait,
        all: Vec<Process>,
        roots: HashSet<u32>,
    }
    impl Bench {
        fn new(all: Vec<Process>) -> Bench {
            let mut b = Bench { wait: Default::default(), roots: [all[0].pid].into(), all };
            assert_eq!(b.run(0.0, None), None);
            b
        }
        /// Two seconds, in which the last process keeps that many cores busy.
        fn run(&mut self, cores: f64, bar: Option<Bar>) -> Option<End> {
            if let Some(p) = self.all.last_mut() {
                p.worked += cores * 2.0;
            }
            self.wait.step(&self.all, &self.roots, bar, 2.0)
        }
        /// When it is over, after how many seconds.
        fn until(&mut self, cores: f64) -> Option<(i32, End)> {
            (1..=60).find_map(|i| self.run(cores, None).map(|e| (i * 2, e)))
        }
    }

    #[test]
    fn work_and_then_silence_is_the_end() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        assert_eq!(b.until(3.0), None);
        assert_eq!(b.until(0.02), Some((20, End::Quiet)));
    }
    #[test]
    fn who_has_not_worked_yet_is_not_done() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        assert_eq!(b.until(0.02), None);
        b.run(2.0, None);
        assert_eq!(b.until(0.0), None, "that was only a click");
    }
    #[test]
    fn a_pause_is_not_the_end_and_a_stir_not_a_new_beginning() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        for _ in 0..5 {
            (0..5).for_each(|_| assert_eq!(b.run(2.0, None), None));
            (0..5).for_each(|_| assert_eq!(b.run(0.0, None), None));
        }
        (0..10).for_each(|_| assert_eq!(b.run(2.0, None), None));
        (0..8).for_each(|_| assert_eq!(b.run(0.0, None), None));
        assert_eq!(b.run(1.0, None), None);
        assert_eq!(b.until(0.0), Some((10, End::Quiet)));
    }
    #[test]
    fn helpers_work_for_it_even_without_their_parent() {
        let mut b = Bench::new(vec![process(5, 1, "setup.exe")]);
        b.all.push(process(6, 5, "real.tmp"));
        assert_eq!(b.run(1.0, None), None);
        b.all.remove(0);
        assert_eq!(b.until(1.0), None);
        b.all.push(process(9, 1, "stranger.exe"));
        assert!(b.until(1.0).is_some_and(|e| e.1 == End::Quiet), "whatever a stranger does");
        b.all.clear();
        assert_eq!(b.run(0.0, None), Some(End::Closed));
    }
    #[test]
    fn a_number_that_was_used_before_makes_no_family() {
        let mut b = Bench::new(vec![process(500, 1, "a.exe")]);
        // It names as its parent a process that began later.
        b.all.push(process(6, 500, "old.exe"));
        assert_eq!(b.until(4.0), None);
        assert!(!b.wait.family.contains_key(&(6, 6)));
    }
    #[test]
    fn the_installer_of_windows_counts_only_for_installers() {
        let mut b = Bench::new(vec![process(5, 1, "msiexec.exe"), process(2, 1, "MsiExec.exe")]);
        assert_eq!(b.until(1.0), None);
        assert_eq!(b.wait.family.len(), 2);
        let b = Bench::new(vec![process(5, 1, "a.exe"), process(2, 1, "msiexec.exe")]);
        assert_eq!(b.wait.family.len(), 1);
    }
    #[test]
    fn explorer_does_not_bring_everything_along() {
        let b = Bench::new(vec![process(5, 1, "explorer.exe"), process(6, 5, "game.exe")]);
        assert_eq!(b.wait.family.len(), 1);
    }
    #[test]
    fn progress_is_better_than_any_guess() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        (0..40).for_each(|_| assert_eq!(b.run(0.0, Some(Bar::Going(40))), None));
        (0..40).for_each(|_| assert_eq!(b.run(0.0, Some(Bar::Paused)), None));
        assert_eq!(b.run(3.0, Some(Bar::Going(97))), None);
        assert_eq!(b.run(3.0, None), None);
        assert_eq!(b.run(3.0, Some(Bar::Going(95))), None, "the next file");
        assert_eq!(b.run(3.0, None), None);
        assert_eq!(b.run(3.0, None), Some(End::Done), "however hard it works");
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        assert_eq!(b.run(0.0, Some(Bar::Failed)), Some(End::Failed));
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        (0..2).for_each(|_| assert_eq!(b.run(0.0, Some(Bar::Going(50))), None));
        assert_eq!(b.until(1.0), None, "the rest is without a number");
        assert_eq!(b.until(0.0), Some((20, End::Quiet)));
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        assert_eq!(b.run(0.0, Some(Bar::Going(100))), None);
        assert_eq!(b.run(0.0, Some(Bar::Going(100))), Some(End::Done), "it stays full");
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        (0..20).for_each(|_| assert_eq!(b.run(2.0, Some(Bar::Going(100))), None, "still writing"));
        (0..20).for_each(|_| assert_eq!(b.run(0.0, Some(Bar::Endless)), None));
        assert_eq!((b.run(0.0, None), b.run(0.0, None)), (None, Some(End::Done)));
    }
    #[test]
    fn a_nap_of_the_computer_changes_nothing() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        (0..10).for_each(|_| assert_eq!(b.run(2.0, None), None));
        assert_eq!(b.wait.step(&b.all, &b.roots, None, 30_000.0), None);
        assert_eq!(b.until(0.0), Some((20, End::Quiet)));
    }
    #[test]
    fn disks_count_as_work_too() {
        let mut b = Bench::new(vec![process(5, 1, "a.exe")]);
        for _ in 0..30 {
            b.all[0].moved += 40_000_000;
            assert_eq!(b.run(0.0, None), None);
        }
        assert_eq!(b.until(0.0), Some((20, End::Quiet)));
    }
}
