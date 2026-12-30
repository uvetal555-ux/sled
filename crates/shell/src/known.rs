//! What well-known programs can do, for those that do not tell Windows themselves. Only what was seen in the program
//! or its source is listed here: a button that does nothing is worse than none.
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::offers::{prism, Offer, Offers};
use smooth_platform::apps::{behind, App};
use smooth_platform::util::{file_stem, process_path, reg_text};
use smooth_platform::wins::version;
use std::path::PathBuf;
use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;

/// A program with a list of its own knows better.
const ENOUGH: usize = 2;
/// Programs that show windows of other apps, and play their sound.
const HOSTS: [&str; 6] = ["chrome", "msedge", "brave", "vivaldi", "opera", "browser"];

fn does(sign: char, title: &str, target: &str, args: &str) -> Offer {
    Offer { title: title.into(), target: target.into(), args: args.into(), sign: Some(sign), ..Default::default() }
}
fn stem(exe: &str) -> String {
    file_stem(exe).to_lowercase()
}

/// Add what we know to what the app says itself.
pub fn add(j: &mut Offers, id: &str, app: &App) {
    if !j.games.is_empty() || j.tasks.len() >= ENOUGH {
        return;
    }
    let mut v = tasks(id, app);
    v.retain(|j| there(&j.target));
    v.append(&mut j.tasks);
    j.tasks = v;
    // Games, like those of Steam, not files that were opened.
    if stem(&app.target) == "prismlauncher" && j.recent.is_empty() {
        j.recent = worlds(&app.target);
    }
}
/// A link works only if a program has signed up for it.
fn there(target: &str) -> bool {
    match target.split_once(':') {
        Some((scheme, _)) if scheme.len() > 1 && !matches!(scheme, "ms-settings") => reg_text(HKEY_CLASSES_ROOT, scheme, "URL Protocol").is_some(),
        _ => true,
    }
}

pub fn tasks(id: &str, app: &App) -> Vec<Offer> {
    let exe = app.target.as_str();
    let web = id.contains("_crx_");
    match (id, stem(exe).as_str()) {
        ("com.squirrel.Discord.Discord", _) => vec![
            does(g::PERSON, tr("Direct messages"), "discord://-/channels/@me", ""),
            does(g::MIC, tr("Voice settings"), "discord://-/settings/voice", ""),
            does(g::BELL, tr("Notifications"), "discord://-/settings/notifications", ""),
            does(g::KEYBOARD, tr("Keyboard shortcuts"), "discord://-/settings/keybinds", ""),
        ],
        // Older ones open, and do nothing else.
        (_, "telegram") if version(exe) >= (6, 5) => {
            let say = |sign, title, link: &str| does(sign, title, exe, &format!("-- \"tg://{link}\""));
            let mut v = vec![say(g::STASH, tr("Saved messages"), "settings/saved-messages")];
            if id == "Telegram.TelegramDesktop" {
                v.push(say(g::SEARCH, tr("Search chats"), "chats/search"));
                v.push(say(g::PERSON, tr("Contacts"), "contacts"));
                v.push(say(g::SETTINGS, tr("Settings"), "settings"));
            }
            v
        }
        // A second one only asks whether that was meant.
        (_, "obs64") if !runs(exe) => vec![does(g::PLAY, tr("Start recording"), exe, "--startrecording"), does(g::CAMERA, tr("Start virtual camera"), exe, "--startvirtualcam")],
        ("com.squirrel.medal.medal", _) => vec![
            does(g::PLAY, tr("Clips"), "medal://library", ""),
            does(g::PICTURE, tr("Screenshots"), "medal://library/screenshots", ""),
            does(g::SCREEN, tr("Recording settings"), "medal://settings/recorder-settings", ""),
            does(g::KEYBOARD, tr("Keyboard shortcuts"), "medal://settings/capture-hotkeys", ""),
        ],
        ("com.nvidia.nvapp", _) => vec![does(g::DOWNLOAD, tr("Drivers"), "nvidiaapp://route/#nvapp/drivers", "")],
        ("MSEdge", _) => vec![does(g::WINDOW, tr("New window"), exe, "--new-window"), does(g::HIDE, tr("New private window"), exe, "--inprivate")],
        ("Microsoft.Windows.Explorer", _) => {
            let folder = |sign, title, name: &str| does(sign, title, "explorer.exe", &format!("shell:{name}"));
            vec![
                folder(g::DOWNLOAD, tr("Downloads"), "Downloads"),
                folder(g::SCREEN, tr("Desktop"), "Desktop"),
                folder(g::FILE, tr("Documents"), "Personal"),
                folder(g::DISK, tr("This PC"), "MyComputerFolder"),
                folder(g::DELETE, tr("Recycle Bin"), "RecycleBinFolder"),
            ]
        }
        ("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", _) => vec![
            does(g::BLUETOOTH, tr("Bluetooth"), "ms-settings:bluetooth", ""),
            does(g::SPEAKER, tr("Sound"), "ms-settings:sound", ""),
            does(g::SCREEN, tr("Display"), "ms-settings:display", ""),
            does(g::NETWORK, tr("Network"), "ms-settings:network-status", ""),
            does(g::REFRESH, tr("Windows Update"), "ms-settings:windowsupdate", ""),
        ],
        ("Microsoft.PowerToysWin32", _) if !exe.is_empty() => vec![
            does(g::SETTINGS, tr("Settings"), exe, "--open-settings"),
            does(g::WINDOW, "FancyZones", exe, "--open-settings=FancyZones"),
            does(g::KEYBOARD, "Keyboard Manager", exe, "--open-settings=KBM"),
        ],
        (_, "everything") => vec![does(g::SEARCH, tr("New window"), exe, "-new-window")],
        _ if app.name == "Claude" && !web => vec![does(g::ADD, tr("New chat"), "claude://claude.ai/new", ""), does(g::CODE, tr("New coding session"), "claude://code/new", "")],
        // Its shortcut may start something else first, which only its name gives away.
        _ if app.name == "Spotify" && !web => vec![does(g::STASH, tr("Liked songs"), "spotify:collection:tracks", ""), does(g::HOME, tr("Home"), "spotify:home", "")],
        _ if app.name == "SoundCloud" && web => {
            let (exe, args) = behind(id);
            if !args.contains("--app-id=") {
                return vec![];
            }
            let page = |sign, title, at: &str| does(sign, title, &exe, &format!("{args} --app-launch-url-for-shortcuts-menu-item=https://soundcloud.com/{at}"));
            vec![page(g::STASH, tr("Liked songs"), "you/likes"), page(g::CLOCK, tr("Listening history"), "you/history")]
        }
        _ => vec![],
    }
}
fn runs(exe: &str) -> bool {
    crate::origin::processes().into_iter().any(|p| process_path(p).is_some_and(|q| q.eq_ignore_ascii_case(exe)))
}

/// The Minecraft instances of Prism Launcher that were played last.
fn worlds(exe: &str) -> Vec<Offer> {
    let Some(home) = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("PrismLauncher")) else { return vec![] };
    let cfg = std::fs::read_to_string(home.join("prismlauncher.cfg")).unwrap_or_default();
    let dir = home.join(prism::value(&cfg, "InstanceDir").unwrap_or("instances"));
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| Some((d.file_name().into_string().ok()?, std::fs::read_to_string(d.path().join("instance.cfg")).ok()?)))
        .filter_map(|(folder, cfg)| {
            let at = prism::value(&cfg, "lastLaunchTime")?.parse::<i64>().ok().filter(|t| *t > 0)?;
            let name = prism::value(&cfg, "name").filter(|n| !n.is_empty()).unwrap_or(&folder);
            Some((at, does(g::PLAY, name, exe, &format!("--launch \"{folder}\""))))
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().take(3).map(|x| x.1).collect()
}

/// Does what this program plays and records belong to the app? `windows`: the programs of its windows.
pub fn belongs(exe: &str, id: &str, app: &App, windows: &[String]) -> bool {
    // A website of its own shares its sound with the whole browser.
    if id.contains("_crx_") || exe.is_empty() {
        return false;
    }
    let same = |a: &str| a.eq_ignore_ascii_case(exe);
    if same(&app.target) {
        return true;
    }
    if HOSTS.contains(&stem(exe).as_str()) {
        return false;
    }
    let within = |dir: &str| dir.len() > 3 && exe.to_lowercase().starts_with(&format!("{}\\", dir.trim_end_matches('\\').to_lowercase()));
    // Some shortcuts lead to an updater that has the program in a folder below it.
    let updater = || app.target.rsplit_once('\\').is_some_and(|(dir, file)| file.eq_ignore_ascii_case("update.exe") && within(dir));
    windows.iter().any(|w| same(w)) || within(&app.place) || updater()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, target: &str) -> App {
        App { name: name.into(), target: target.into(), ..Default::default() }
    }

    #[test]
    fn sound_belongs_to_the_program_that_makes_it() {
        let discord = app("Discord", r"C:\U\Discord\Update.exe");
        assert!(belongs(r"C:\U\Discord\app-1.0\Discord.exe", "d", &discord, &[]));
        assert!(!belongs(r"C:\U\DiscordCanary\app-1.0\Discord.exe", "d", &discord, &[]));
        let chrome = r"C:\P\chrome.exe".to_string();
        assert!(belongs(&chrome, "Chrome", &app("Chrome", &chrome), &[]));
        // Another app that Chrome shows must not silence all of Chrome.
        assert!(!belongs(&chrome, "Chrome._crx_abc", &app("Site", r"C:\P\chrome_proxy.exe"), std::slice::from_ref(&chrome)));
        assert!(!belongs(&chrome, "other", &app("Other", r"C:\O\o.exe"), std::slice::from_ref(&chrome)));
        assert!(belongs(r"C:\G\Game\bin\g.exe", "steam:1", &App { place: r"C:\G\Game".into(), ..Default::default() }, &[]));
        assert!(!belongs(r"C:\G\Game2\g.exe", "steam:1", &App { place: r"C:\G\Game".into(), ..Default::default() }, &[]));
    }
    #[test]
    fn a_list_of_its_own_stays_as_it_is() {
        let one = Offer { title: "x".into(), ..Default::default() };
        let mut j = Offers { tasks: vec![one.clone(); 2], ..Default::default() };
        add(&mut j, "Microsoft.Windows.Explorer", &App::default());
        assert_eq!(j.tasks.len(), 2);
        let mut j = Offers { tasks: vec![one.clone()], ..Default::default() };
        add(&mut j, "Microsoft.Windows.Explorer", &App::default());
        assert_eq!((j.tasks.len(), j.tasks.last()), (6, Some(&one)));
    }
    #[test]
    fn nothing_is_made_up_for_the_rest() {
        assert!(tasks("x", &app("Notes", r"C:\n.exe")).is_empty());
        assert!(tasks(r"C:\T\unins000.exe", &app("Telegram", r"C:\T\unins000.exe")).is_empty());
        assert!(!there("no-such-link-anywhere://x") && there("ms-settings:sound") && there(r"C:\x.exe") && there("explorer.exe"));
    }
}
