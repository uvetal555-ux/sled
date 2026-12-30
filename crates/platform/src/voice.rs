//! The sound and the microphone of one program.
//!
//! Windows can silence what a program plays, but not what it records, so the microphone itself is turned off. Which
//! one that was is written to a file first: as long as the file exists it is ours to turn on again, when the program
//! is done with it, on exit, by the guard process, or on the next start.
use crate::audio::{controls, enumerator, sessions};
use crate::util::{data_dir, take};
use std::path::PathBuf;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// The note is read and written by several threads.
static TURN: Mutex<()> = Mutex::new(());

fn note() -> PathBuf {
    data_dir().join("microphone.txt")
}
fn noted() -> Vec<String> {
    std::fs::read_to_string(note()).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(String::from).collect()
}
fn write(ids: &[String]) -> bool {
    if ids.is_empty() {
        return std::fs::remove_file(note()).is_ok();
    }
    std::fs::write(note(), ids.join("\n")).is_ok()
}

/// The program that is heard, or would be if it were not silenced, and whether it is.
pub fn sound(belongs: &dyn Fn(&str) -> bool) -> Option<(String, bool)> {
    let d = unsafe { enumerator().ok()?.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()? };
    sessions(&d).into_iter().find(|s| (s.playing || s.muted) && !s.exe.is_empty() && belongs(&s.exe)).map(|s| (s.exe, s.muted))
}

/// The microphones the programs are listening to, and those programs.
fn listening(belongs: &dyn Fn(&str) -> bool) -> Result<Vec<(IMMDevice, Vec<String>)>> {
    unsafe {
        let all = enumerator()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        for d in (0..all.GetCount()?).filter_map(|i| all.Item(i).ok()) {
            let mut exes: Vec<String> = controls(&d).unwrap_or_default().into_iter().filter(|c| c.0.GetState().is_ok_and(|s| s == AudioSessionStateActive) && belongs(&c.2)).map(|c| c.2).collect();
            exes.dedup();
            if !exes.is_empty() {
                out.push((d, exes));
            }
        }
        Ok(out)
    }
}
fn switch(d: &IMMDevice) -> Result<IAudioEndpointVolume> {
    unsafe { d.Activate(CLSCTX_ALL, None) }
}
fn off(v: &IAudioEndpointVolume) -> bool {
    unsafe { v.GetMute().is_ok_and(|m| m.as_bool()) }
}

/// The programs that are listening, and whether their microphone is off. `None` if nobody listens.
pub fn microphone(belongs: &dyn Fn(&str) -> bool) -> Option<(Vec<String>, bool)> {
    let all = listening(belongs).ok().filter(|v| !v.is_empty())?;
    let quiet = all.iter().all(|(d, _)| switch(d).is_ok_and(|v| off(&v)));
    let mut exes: Vec<String> = all.into_iter().flat_map(|a| a.1).collect();
    exes.sort();
    exes.dedup();
    Some((exes, quiet))
}
/// Turn off the microphone these programs listen to, or turn it on again. Says whether it worked.
pub fn hush(exes: &[String], quiet: bool) -> bool {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let all = listening(&|e| exes.iter().any(|x| x == e)).unwrap_or_default();
    let mut done = !all.is_empty();
    for (d, _) in &all {
        let Ok(v) = switch(d) else {
            done = false;
            continue;
        };
        if quiet && !off(&v) {
            let Ok(id) = (unsafe { d.GetId() }).map(take) else { continue };
            let mut ids = noted();
            if !ids.contains(&id) {
                ids.push(id);
            }
            // Without the note nobody would turn it on again.
            done &= write(&ids) && unsafe { v.SetMute(true, std::ptr::null()) }.is_ok();
        } else if !quiet {
            done &= unsafe { v.SetMute(false, std::ptr::null()) }.is_ok();
        }
    }
    if !quiet {
        restore();
    }
    done
}
/// Whatever we have turned off is for somebody else to turn on from now on.
pub fn hand_over() -> Vec<String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ids = noted();
    if !ids.is_empty() {
        write(&[]);
    }
    ids
}
/// Turn on whatever we have turned off. One that is unplugged stays noted for the next time.
pub fn give_back() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    restore();
}
fn restore() {
    let ids = noted();
    if ids.is_empty() {
        return;
    }
    // Asked for from the interface and from processes that have nothing to do with sound.
    let _ = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(e) = enumerator() else { return };
        let on = |id: &String| -> Result<()> { switch(&e.GetDevice(&HSTRING::from(id))?)?.SetMute(false, std::ptr::null()) };
        write(&ids.into_iter().filter(|id| on(id).is_err()).collect::<Vec<_>>());
    })
    .join();
}
