//! Living next to Smooth, the program this is a fork of: its settings are taken over once, and only one
//! of the two may look after the taskbar.
use smooth_core::{i18n, APP, ORIGIN};
use smooth_platform::{util, vault};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The names Smooth gives its window and its message, and the number that asks it to end.
const HOST: PCWSTR = w!("SmoothShellHost");
const CALL: PCWSTR = w!("SmoothShellCall");
const QUIT: usize = 2;
/// What belongs to the running copy and not to the user.
const NOT_OURS: [&str; 3] = ["update.json", "taskbar.txt", "crash.txt"];

/// The first start: begin with the settings and lists of Smooth. Its own folder stays as it is.
pub fn adopt() {
    let ours = util::data_dir();
    if std::env::var_os("SMOOTH_HOME").is_some() || ours.exists() {
        return;
    }
    let theirs = ours.with_file_name(ORIGIN);
    if theirs.is_dir() {
        let _ = take_over(&theirs, &ours);
    }
}
/// All or nothing: a folder that is half there would never be completed.
fn take_over(from: &Path, to: &Path) -> std::io::Result<()> {
    let part = to.with_extension("part");
    let _ = std::fs::remove_dir_all(&part);
    copy(from, &part, &NOT_OURS).and_then(|_| move_pictures(&part.join("stash.json"), from, to)).and_then(|_| std::fs::rename(&part, to)).inspect_err(|_| drop(std::fs::remove_dir_all(&part)))
}
/// What was copied names its pictures with the whole path. They have come along, so it should name ours.
fn move_pictures(list: &Path, from: &Path, to: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind;
    let text = match vault::read(list) {
        // Sealed by somebody else, it is of no use to anybody here. The rest is.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => return Ok(()),
        text => String::from_utf8_lossy(&text?).into_owned(),
    };
    // As it is written inside the quotes of a JSON file.
    let written = |p: &Path| p.join("stash").join("").to_string_lossy().replace('\\', r"\\");
    std::fs::write(list, vault::seal(text.replace(&written(from), &written(to)).into_bytes()))
}
fn copy(from: &Path, to: &Path, without: &[&str]) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for f in std::fs::read_dir(from)? {
        let f = f?;
        let (name, kind) = (f.file_name(), f.file_type()?);
        if without.iter().any(|w| name.eq_ignore_ascii_case(w)) {
            continue;
        }
        if kind.is_dir() {
            copy(&f.path(), &to.join(name), &[])?;
        } else if kind.is_file() {
            std::fs::copy(f.path(), to.join(name))?;
        }
    }
    Ok(())
}

/// `true` when the taskbar is ours to look after. If Smooth is running, the user decides.
pub fn step_in() -> bool {
    let Ok(h) = (unsafe { FindWindowW(HOST, None) }) else { return true };
    if std::env::var_os("SMOOTH_TEST").is_some() {
        return false;
    }
    // What starts with Windows is for the user to change, not for us.
    if say(&question(crate::install::begins(ORIGIN)), MB_YESNO | MB_ICONQUESTION) != IDYES {
        return false;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let file = util::process_path(pid);
        // It may have ended while the question was open.
        let _ = PostMessageW(Some(h), RegisterWindowMessageW(CALL), WPARAM(QUIT), LPARAM(0));
        // Its guard gives the taskbar back a moment later, and must not take it from us again.
        if !gone(pid, file.as_deref(), Duration::from_secs(20)) {
            say(stuck(), MB_OK | MB_ICONERROR);
            return false;
        }
    }
    true
}

fn say(text: &str, kind: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), kind | MB_SETFOREGROUND) }
}
/// Not in the lists of texts: there the name of Smooth would become ours.
fn question(starts: bool) -> String {
    let (ask, start) = match i18n::language_code() {
        "ru" => (
            "Сейчас работает Smooth, а две панели одновременно мешают друг другу. Закрыть Smooth и запустить Sled?",
            "Smooth по-прежнему запускается вместе с Windows. Отключить это можно в Диспетчере задач, а Sled включается в его настройках.",
        ),
        "pl" => (
            "Smooth jest uruchomiony, a dwa paski naraz przeszkadzają sobie nawzajem. Zamknąć Smooth i uruchomić Sled?",
            "Smooth nadal uruchamia się z systemem Windows. Możesz to wyłączyć w Menedżerze zadań, a Sled włączyć w jego ustawieniach.",
        ),
        _ => (
            "Smooth is running, and two bars at once get in each other's way. Close Smooth and start Sled?",
            "Smooth still starts with Windows. You can turn that off in Task Manager, and turn Sled on in its settings.",
        ),
    };
    if starts {
        format!("{ask}\n\n{start}")
    } else {
        ask.into()
    }
}
fn stuck() -> &'static str {
    match i18n::language_code() {
        "ru" => "Smooth не закрылся. Закройте его сами и запустите Sled ещё раз.",
        "pl" => "Smooth się nie zamknął. Zamknij go samodzielnie i uruchom Sled ponownie.",
        _ => "Smooth did not close. Close it yourself and start Sled again.",
    }
}

/// Wait until neither that process nor another one from the same file is left.
fn gone(pid: u32, file: Option<&str>, time: Duration) -> bool {
    let since = Instant::now();
    loop {
        let left = processes().into_iter().any(|p| p == pid || file.is_some_and(|f| util::process_path(p).is_some_and(|q| q.eq_ignore_ascii_case(f))));
        if !left {
            return true;
        }
        if since.elapsed() > time {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
pub fn processes() -> Vec<u32> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e);
        while more.is_ok() {
            v.push(e.th32ProcessID);
            more = Process32NextW(s, &mut e);
        }
        let _ = CloseHandle(s);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn takes_over_what_belongs_to_the_user() {
        let dir = std::env::temp_dir().join(format!("sled-origin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (from, to) = (dir.join("Smooth"), dir.join("Sled"));
        std::fs::create_dir_all(from.join("stash")).unwrap();
        for f in ["config.toml", "stash.json", "stash/1.png", "update.json", "taskbar.txt"] {
            std::fs::write(from.join(f), f).unwrap();
        }
        let picture = |home: &Path| vec![home.join("stash").join("1.png"), "C:\\Smooth\\stash.png".into()];
        let read = |home: &Path| smooth_core::store::load_with::<Vec<std::path::PathBuf>>(&home.join("stash.json"), vault::unseal);
        std::fs::write(from.join("stash.json"), vault::seal(serde_json::to_vec(&picture(&from)).unwrap())).unwrap();
        take_over(&from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("stash/1.png")).unwrap(), "stash/1.png");
        assert!(to.join("config.toml").exists());
        assert_eq!(read(&to), picture(&to));
        assert_eq!(read(&from), picture(&from));
        assert!(!to.join("update.json").exists() && !to.join("taskbar.txt").exists());
        assert!(from.join("update.json").exists() && !to.with_extension("part").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn sees_processes_by_their_file() {
        let me = util::process_path(std::process::id()).unwrap();
        assert!(processes().contains(&std::process::id()));
        assert!(!gone(0xFFFF_FFF0, Some(&me), Duration::ZERO));
        assert!(gone(0xFFFF_FFF0, Some(r"C:\nowhere\smooth.exe"), Duration::ZERO));
    }
}
