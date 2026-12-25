//! What was copied may be a password, so it is not left on the disk for anybody to read. Windows seals it
//! with a key that only this user of this computer has. Programs this user runs can still ask for it.
use serde::{de::DeserializeOwned, Serialize};
use smooth_core::store;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

/// `stash.json` → `stash.sealed`.
fn sealed(path: &Path) -> PathBuf {
    path.with_extension("sealed")
}

/// Like `store::load`. What an older version left there as plain text is sealed on the way.
pub fn load<T: DeserializeOwned + Default + Serialize>(path: &Path) -> T {
    let file = sealed(path);
    for wait in [0, 50, 150, 400, 900] {
        std::thread::sleep(Duration::from_millis(wait));
        match std::fs::read(&file) {
            Ok(b) => {
                return open(&b).and_then(|b| Ok(serde_json::from_slice(&b)?)).unwrap_or_else(|_| {
                    // From another computer, or damaged. Kept, but not read.
                    let _ = std::fs::rename(&file, file.with_extension("bad"));
                    T::default()
                });
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let there = path.exists();
                let value = store::load(path);
                if there {
                    let _ = save(path, &value);
                }
                return value;
            }
            Err(_) => {}
        }
    }
    // Busy for that long: the next save must not take its place.
    let _ = std::fs::rename(&file, file.with_extension("bad"));
    T::default()
}

/// Like `store::save`. The plain file goes only when the sealed one is there.
pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    store::write_atomic(&sealed(path), &seal(&serde_json::to_vec(value)?)?)?;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn seal(b: &[u8]) -> Result<Vec<u8>> {
    let (from, mut to) = (blob(b)?, CRYPT_INTEGER_BLOB::default());
    unsafe {
        CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        Ok(take(to))
    }
}
fn open(b: &[u8]) -> Result<Vec<u8>> {
    let (from, mut to) = (blob(b)?, CRYPT_INTEGER_BLOB::default());
    unsafe {
        CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        Ok(take(to))
    }
}
fn blob(b: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    let n = u32::try_from(b.len()).map_err(|_| Error::from(ErrorKind::FileTooLarge))?;
    Ok(CRYPT_INTEGER_BLOB { cbData: n, pbData: b.as_ptr() as _ })
}
/// Take over what Windows has allocated.
unsafe fn take(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        if b.pbData.is_null() {
            return vec![];
        }
        let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(b.pbData as _)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    type List = Vec<String>;
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sled-vault-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn nothing_readable_is_left_on_the_disk() {
        let d = dir("plain");
        let path = d.join("stash.json");
        let list: List = vec!["correct horse".into(), "пароль".into()];
        // Written by a version that did not seal.
        store::save(&path, &list).unwrap();
        assert_eq!(load::<List>(&path), list);
        assert!(!path.exists());
        for f in std::fs::read_dir(&d).unwrap().flatten() {
            let b = std::fs::read(f.path()).unwrap();
            assert!(!b.windows(5).any(|w| w == b"horse"), "{:?}", f.path());
        }
        assert_eq!(load::<List>(&path), list);
        save(&path, &List::new()).unwrap();
        assert_eq!(load::<List>(&path), List::new());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_damaged_file_is_kept_aside() {
        let d = dir("bad");
        let path = d.join("stash.json");
        assert_eq!(load::<List>(&path), List::new());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::write(sealed(&path), "not sealed by anybody").unwrap();
        assert_eq!(load::<List>(&path), List::new());
        assert!(!sealed(&path).exists() && d.join("stash.bad").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
