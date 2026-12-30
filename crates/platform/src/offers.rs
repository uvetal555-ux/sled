//! What Windows shows on a right click on an app in its taskbar: the things last opened with it, and the shortcuts the
//! program itself has put there. Everything is read from this computer, when somebody asks for it.
use crate::util::{reg_u32, take};
use smooth_core::offers::{file_name, Offer, Offers, Reader, Section};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

/// More than this is not read: nobody looks through a long list under an icon.
const MOST: usize = 12;

/// `System.AppUserModel.ActivationContext`: what an app from the Store is told when started from its list.
const CONTEXT: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 20 };
const STORE: &str = r"shell:AppsFolder\";

/// Do it. `app`: the id of the app it is listed under, and its program.
pub fn open(j: &Offer, app: (&str, &str)) -> bool {
    unsafe {
        let store = || CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_ALL);
        if let Some(id) = j.target.strip_prefix(STORE) {
            return store().and_then(|m| m.ActivateApplication(&HSTRING::from(id), &HSTRING::from(&j.args), AO_NONE)).is_ok();
        }
        if j.file {
            let (id, exe) = app;
            if id.contains('!') {
                let there = || {
                    let one: IShellItemArray = SHCreateShellItemArrayFromShellItem(&crate::apps::item(&j.target)?)?;
                    store()?.ActivateForFile(&HSTRING::from(id), &one, w!("open"))
                };
                if there().is_ok() {
                    return true;
                }
            } else if exe.to_lowercase().ends_with(".exe") && Path::new(exe).is_file() {
                return crate::util::run(exe, &format!("\"{}\"", j.target), false);
            }
        }
        crate::util::run_in(&j.target, &j.args, &j.dir, false)
    }
}

/// `id`: the name of the app in `shell:AppsFolder`.
pub fn of(id: &str) -> Offers {
    let steam = id.to_lowercase().ends_with(r"\steam.exe");
    // Steam keeps its list under another name than its shortcut has.
    let mut out = listed(if steam { "Valve.Steam.Client" } else { id });
    if steam {
        out.games = crate::apps::played(4);
    }
    out
}
fn listed(id: &str) -> Offers {
    // Windows can be told not to show what was opened. What a program offers to do is something else.
    let told = reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackDocs") != Some(0);
    let mut out = Offers::default();
    let file = folder().map(|d| d.join(format!("{}.customDestinations-ms", file_name(id))));
    if let Some(b) = file.and_then(|f| std::fs::read(f).ok()) {
        own(&b, told, &mut out);
    }
    if told {
        for j in documents(id).unwrap_or_default() {
            out.add_recent(j);
        }
    }
    out
}
fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Recent\CustomDestinations"))
}

/// The list a program has made itself.
fn own(b: &[u8], told: bool, out: &mut Offers) {
    let mut r = Reader::new(b);
    while let Some((section, n)) = r.section() {
        for _ in 0..n {
            let Some(rest) = r.link() else { return };
            let Some((link, used)) = load(rest) else { return };
            r.skip(used);
            if let Some(j) = read(&link).filter(|j| !j.ends() && !passing(&j.args)) {
                match section {
                    Section::Tasks if out.tasks.len() < MOST => out.tasks.push(j),
                    Section::Own if told => out.add_recent(j),
                    _ => {}
                }
            }
        }
        if !r.end() {
            return;
        }
    }
}
/// Started for a while with settings kept in the temporary folder, a browser lists itself with those.
fn passing(args: &str) -> bool {
    let dir = std::env::temp_dir().to_string_lossy().to_lowercase();
    !dir.is_empty() && args.to_lowercase().contains(&dir)
}
/// A shortcut, and how many bytes it took.
fn load(b: &[u8]) -> Option<(IShellLinkW, usize)> {
    unsafe {
        let s = SHCreateMemStream(Some(b))?;
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut at = 0;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut at)).ok()?;
        Some((l, at as usize))
    }
}
fn read(l: &IShellLinkW) -> Option<Offer> {
    unsafe {
        let text = |f: &dyn Fn(&mut [u16]) -> Result<()>| {
            let mut b = [0u16; 2048];
            f(&mut b).map(|_| crate::util::text(&b)).unwrap_or_default()
        };
        let store = l.cast::<IPropertyStore>().ok();
        let prop = |k: &PROPERTYKEY| {
            let v = store.as_ref()?.GetValue(k).ok()?;
            Some(PropVariantToStringAlloc(&v).ok().map(take)?).filter(|t| !t.is_empty())
        };
        // A line between two groups.
        if prop(&PKEY_AppUserModel_IsDestListSeparator).is_some_and(|v| v != "0") {
            return None;
        }
        // Its menu starts any app as administrator.
        let admin = SLDF_RUNAS_USER.0 as u32;
        if l.cast::<IShellLinkDataList>().ok().and_then(|d| d.GetFlags().ok()).is_some_and(|f| f & admin != 0) {
            return None;
        }
        let mut target = text(&|b| l.GetPath(b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32));
        if target.is_empty() {
            let list = l.GetIDList().ok()?;
            let item = SHCreateItemFromIDList::<IShellItem>(list);
            CoTaskMemFree(Some(list as _));
            target = item.ok()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(take).ok()?;
            if target.starts_with("::") {
                target.insert_str(0, "shell:");
            }
        }
        let mut args = text(&|b| l.GetArguments(b));
        // An app from the Store goes by its id, and is told what to do in a way of its own.
        if let Some(app) = prop(&PKEY_AppUserModel_ID).filter(|a| a.contains('!') && target.ends_with(a.as_str())) {
            target = format!("{STORE}{app}");
            args = prop(&CONTEXT).unwrap_or(args);
        }
        let mut icon = [0u16; 1024];
        let mut index = 0;
        let _ = l.GetIconLocation(&mut icon, &mut index);
        let name = prop(&PKEY_Title).or_else(|| Some(text(&|b| l.GetDescription(b))).filter(|t| !t.is_empty()));
        let title = plain(name.unwrap_or_else(|| last_part(&target)));
        let target = expand(&target);
        (!title.is_empty() && !target.is_empty()).then(|| Offer {
            title,
            target,
            args,
            dir: expand(&text(&|b| l.GetWorkingDirectory(b))),
            icon: (expand(&crate::util::text(&icon)), index),
            file: false,
            sign: None,
        })
    }
}
fn last_part(p: &str) -> String {
    Path::new(p).file_name().map_or_else(|| p.to_string(), |n| n.to_string_lossy().into_owned())
}
fn expand(s: &str) -> String {
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    if !s.contains('%') {
        return s.into();
    }
    let mut b = [0u16; 2048];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut b)) } as usize;
    if n == 0 || n > b.len() {
        s.into()
    } else {
        crate::util::text(&b)
    }
}
/// Some names are only the place in a program where the name is: `@C:\x.dll,-12`.
fn plain(s: String) -> String {
    if !s.starts_with('@') {
        return s;
    }
    let mut b = [0u16; 512];
    unsafe { SHLoadIndirectString(&HSTRING::from(&s), &mut b, None) }.map(|_| crate::util::text(&b)).unwrap_or_default()
}

/// What Windows noted down itself: the documents last opened with the app.
fn documents(id: &str) -> Result<Vec<Offer>> {
    unsafe {
        let l: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
        l.SetAppID(&HSTRING::from(id))?;
        let list: IObjectArray = l.GetList(ADLT_RECENT, MOST as u32)?;
        let mut out = vec![];
        for i in 0..list.GetCount()? {
            if let Ok(link) = list.GetAt::<IShellLinkW>(i) {
                out.extend(read(&link));
            } else if let Ok(item) = list.GetAt::<IShellItem>(i) {
                let (Ok(path), Ok(title)) = (item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING), item.GetDisplayName(SIGDN_NORMALDISPLAY)) else { continue };
                out.push(Offer { target: take(path), title: take(title), file: true, ..Default::default() });
            }
        }
        Ok(out)
    }
}
