//! What we keep sealed besides the pictures and the list of what was copied, which `vault` looks after. Before 0.7 Sled
//! sealed that list too, in files of its own without a mark in front. They are taken over from here.
use serde::{de::DeserializeOwned, Serialize};
use smooth_core::store;
use smooth_platform::vault::{seal, unseal, MARK};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// `stash.json` → `stash.sealed`.
fn sealed(path: &Path) -> PathBuf {
    path.with_extension("sealed")
}
fn written(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}
/// Another program may be busy with the file for a moment.
fn bytes(file: &Path) -> Result<Vec<u8>> {
    let mut last = Error::from(ErrorKind::NotFound);
    for wait in [0, 50, 150, 400, 900] {
        std::thread::sleep(Duration::from_millis(wait));
        match std::fs::read(file) {
            Err(e) if e.kind() != ErrorKind::NotFound => last = e,
            done => return done,
        }
    }
    Err(last)
}
fn open(b: Vec<u8>) -> Result<Vec<u8>> {
    // Ours had no mark.
    unseal(if b.starts_with(MARK) { b } else { [MARK, &b].concat() })
}
/// Kept, but not read again: from another computer, or damaged.
fn aside(file: &Path) {
    let _ = store::keep_bad(file, false);
}

/// Like `store::load_with`, for a list that may still lie in our old file. That goes only when the new one can be read.
pub fn move_in<T: DeserializeOwned + Default>(path: &Path) -> T {
    let old = sealed(path);
    let usual = || store::load_with(path, unseal);
    if !old.exists() {
        return usual();
    }
    // The last time the old one could be read, but not removed.
    if written(path) > written(&old) {
        aside(&old);
        return usual();
    }
    let Some((plain, value)) = bytes(&old).and_then(open).ok().and_then(|b| serde_json::from_slice(&b).ok().map(|v| (b, v))) else {
        aside(&old);
        return usual();
    };
    let moved = store::write_atomic(path, &seal(plain.clone())).is_ok() && smooth_platform::vault::read(path).is_ok_and(|b| b == plain);
    if moved {
        let _ = std::fs::remove_file(&old);
    }
    value
}

/// Something small that has always had a file of its own, sealed by whichever version.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let file = sealed(path);
    match bytes(&file) {
        Err(e) if e.kind() == ErrorKind::NotFound => T::default(),
        // In a folder somebody chose nothing is sealed.
        Ok(b) => serde_json::from_slice(&b).ok().or_else(|| serde_json::from_slice(&open(b).ok()?).ok()).unwrap_or_else(|| {
            aside(&file);
            T::default()
        }),
        Err(_) => {
            aside(&file);
            T::default()
        }
    }
}
pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    store::write_atomic(&sealed(path), &seal(serde_json::to_vec(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    type List = Vec<String>;
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sled-sealed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// As Sled 0.6 left it.
    fn before(path: &Path, list: &List) {
        let b = seal(serde_json::to_vec(list).unwrap());
        std::fs::write(sealed(path), b.strip_prefix(MARK).unwrap()).unwrap();
    }
    fn some() -> List {
        vec!["correct horse".into(), "пароль".into()]
    }
    #[test]
    fn the_old_list_moves_and_stays_sealed() {
        let d = dir("move");
        let path = d.join("stash.json");
        assert_eq!(move_in::<List>(&path), List::new());
        before(&path, &some());
        assert_eq!(move_in::<List>(&path), some());
        assert!(!sealed(&path).exists() && path.exists());
        assert!(!std::fs::read(&path).unwrap().windows(5).any(|w| w == b"horse"));
        assert_eq!(move_in::<List>(&path), some());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn whichever_was_written_last_counts() {
        let d = dir("twice");
        let path = d.join("stash.json");
        let later = |p: &Path, s| std::fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::now() + Duration::from_secs(s)).unwrap();
        std::fs::write(&path, b"[\"older\"]").unwrap();
        before(&path, &some());
        later(&sealed(&path), 60);
        assert_eq!(move_in::<List>(&path), some());
        before(&path, &vec!["left behind".into()]);
        later(&path, 120);
        assert_eq!(move_in::<List>(&path), some());
        assert!(d.join("stash.bad").exists() && !sealed(&path).exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn what_cannot_be_moved_is_not_lost() {
        let d = dir("stuck");
        let path = d.join("stash.json");
        before(&path, &some());
        // Nothing can take the place of a folder.
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("x"), "").unwrap();
        std::fs::File::options().write(true).open(sealed(&path)).unwrap().set_modified(SystemTime::now() + Duration::from_secs(60)).unwrap();
        assert_eq!(move_in::<List>(&path), some());
        assert!(sealed(&path).exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn small_things_are_read_from_either_version() {
        let d = dir("small");
        let path = d.join("phone");
        assert_eq!(load::<List>(&path), List::new());
        before(&path, &some());
        assert_eq!(load::<List>(&path), some());
        save(&path, &some()).unwrap();
        assert!(std::fs::read(sealed(&path)).unwrap().starts_with(MARK));
        assert_eq!(load::<List>(&path), some());
        std::fs::write(sealed(&path), "not sealed by anybody").unwrap();
        assert_eq!(load::<List>(&path), List::new());
        assert!(!sealed(&path).exists() && d.join("phone.bad").exists());
        // Pictures that are on no list are kept for a while after it was lost, not after it was written.
        std::fs::write(sealed(&path), "damaged").unwrap();
        std::fs::File::options().write(true).open(sealed(&path)).unwrap().set_modified(SystemTime::now() - Duration::from_secs(90 * 86400)).unwrap();
        assert_eq!(load::<List>(&path), List::new());
        assert!(written(&d.join("phone.bad")).unwrap().elapsed().is_ok_and(|t| t.as_secs() < 3600));
        std::fs::remove_dir_all(d).unwrap();
    }
}
