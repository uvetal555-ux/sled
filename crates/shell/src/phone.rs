//! One clipboard with an iPhone in the same network. An iPhone lets nobody watch its clipboard, so it is the phone that
//! calls, when its back is tapped twice: it brings what it has and leaves with whatever is newer. The address it calls
//! is a secret, and without it there is nothing to be had here.
use crate::app::{file, App};
use crate::jobs::{keep_picture, Link, Msg};
use crate::sealed;
use crate::state::*;
use crate::views::topic;
use serde::{Deserialize, Serialize};
use smooth_core::i18n::{language_code, tr};
use smooth_core::phone::{self, brought, near, same_secret, way, Brought, Head, Print, Way, CELLS, HEAD, LARGEST, SIDE};
use smooth_core::stash::{Picture, StashKind};
use smooth_platform as os;
use smooth_platform::clipboard::{Clip, Ready};
use smooth_platform::image::{self, Pixels};
use std::borrow::Cow;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// A thing copied on the computer this long ago, in seconds, is what somebody wants to have on the phone.
const FRESH: i64 = 120;
/// How long to wait for the next few bytes, and for all of them.
const PATIENCE: Duration = Duration::from_secs(10);
const LONGEST: Duration = Duration::from_secs(90);
/// So many calls at a time are more than one phone makes.
const GUESTS: usize = 6;

/// Where the phone calls. Kept, so that it has to be told only once.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    token: String,
    port: u16,
}
impl Kept {
    fn new() -> Option<Kept> {
        let b = os::util::random::<18>()?;
        let port = 41_000 + u16::from_le_bytes([b[16], b[17]]) % 8000;
        Some(Kept { token: b[..16].iter().map(|b| format!("{b:02x}")).collect(), port })
    }
}
fn kept() -> std::path::PathBuf {
    file("phone.json")
}
/// What both had after the last call.
fn last() -> std::path::PathBuf {
    file("phone-last.json")
}

/// When something was last copied on the computer.
static COPIED: AtomicI64 = AtomicI64::new(0);
pub fn copied() {
    COPIED.store(os::util::now(), SeqCst);
}

/// What comes from the phone, for the interface.
pub enum Call {
    /// Something to keep, and, if `put`, to have on the clipboard. The phone waits for the answer.
    Bring { kind: StashKind, picture: Option<Picture>, put: Option<Ready>, done: SyncSender<bool> },
    /// It went well.
    Met,
    /// A picture Windows has no way to read.
    Strange,
}

/// Something that can be on both clipboards.
#[derive(Clone)]
enum Thing {
    Text(String),
    /// The points, and the file if there is one.
    Picture(Pixels, Option<(Vec<u8>, &'static str)>),
}
impl Thing {
    fn picture(b: Vec<u8>) -> Option<Thing> {
        let kind = phone::picture(&b)?;
        Some(Thing::Picture(image::upright(&b, SIDE).ok()?, Some((b, kind))))
    }
    fn text(&self) -> Option<String> {
        match self {
            Thing::Text(t) => Some(t.clone()),
            _ => None,
        }
    }
    fn print(&self) -> Print {
        match self {
            Thing::Text(t) => Print::text(t),
            Thing::Picture(p, _) => Print::picture(p.w, p.h, &p.shrink(CELLS, CELLS).bgra),
        }
    }
    fn answer(self) -> Answer {
        match self {
            Thing::Text(t) => ("text/plain; charset=utf-8".into(), t.into_bytes()),
            Thing::Picture(_, Some((b, kind))) => (kind.into(), b),
            Thing::Picture(p, None) => ("image/png".into(), image::png(&p).unwrap_or_default()),
        }
    }
}
type Answer = (Cow<'static, str>, Vec<u8>);
const NOTHING: Answer = (Cow::Borrowed("text/plain; charset=utf-8"), Vec::new());

/// The clipboard of the computer.
trait Desk: Send + Sync {
    fn look(&self) -> Option<Thing>;
    /// Keep it, and `put` it on the clipboard.
    fn take(&self, t: &Thing, put: bool) -> bool;
    fn fresh(&self) -> bool;
    /// Something to tell the interface.
    fn tell(&self, c: Call);
    fn remember(&self, both: &Option<Print>);
}
struct Real(Mutex<Link>);
impl Real {
    fn new(link: &Link) -> Box<Real> {
        Box::new(Real(Mutex::new(link.clone())))
    }
}
impl Desk for Real {
    fn look(&self) -> Option<Thing> {
        // Some other program may be busy with it.
        let clip = (0..3).find_map(|i| {
            std::thread::sleep(Duration::from_millis(60 * i));
            os::clipboard::read(0)
        });
        match clip? {
            Clip::Text(t) => Some(Thing::Text(t)),
            Clip::Image(p) => Some(Thing::Picture(p, None)),
            Clip::Png(b) => Thing::picture(b),
            // One picture in a folder is a picture too.
            Clip::Files(f) => match &f[..] {
                [one] if looks_like_picture(one) && std::fs::metadata(one).is_ok_and(|m| m.is_file() && m.len() <= LARGEST as u64) => Thing::picture(os::vault::read(one).ok()?),
                _ => None,
            },
        }
    }
    fn take(&self, t: &Thing, put: bool) -> bool {
        let (kind, picture) = match t {
            Thing::Text(t) => (StashKind::Text(t.clone()), None),
            Thing::Picture(p, file) => {
                let whole = file.as_ref().filter(|f| f.1 == "image/png" && p.w.max(p.h) < SIDE).map(|f| &f.0[..]);
                let Some(c) = keep_picture(p, whole, false) else { return false };
                (c.kind, c.picture)
            }
        };
        let put = put.then(|| match &kind {
            StashKind::Image(p) => os::vault::read(p).ok().map(Clip::Png),
            _ => t.text().map(Clip::Text),
        });
        let put = match put {
            Some(None) => return false,
            p => p.flatten().map(|c| Ready::new(&c)),
        };
        let (done, answer) = sync_channel(1);
        self.tell(Call::Bring { kind, picture, put, done });
        answer.recv_timeout(Duration::from_secs(8)).unwrap_or(false)
    }
    fn fresh(&self) -> bool {
        (0..FRESH).contains(&(os::util::now() - COPIED.load(SeqCst)))
    }
    fn tell(&self, c: Call) {
        lock(&self.0).send(Msg::Phone(c));
    }
    fn remember(&self, both: &Option<Print>) {
        let _ = sealed::save(&last(), both);
    }
}
fn looks_like_picture(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or("").to_lowercase();
    ["png", "jpg", "jpeg", "gif", "webp", "heic", "tif", "tiff"].contains(&end.as_str())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct House {
    token: String,
    port: u16,
    both: Mutex<Option<Print>>,
    guests: AtomicUsize,
    closed: AtomicBool,
    desk: Box<dyn Desk>,
}
impl House {
    /// The phone has come with this. What it leaves with is what is on both clipboards from now on. Whatever happens,
    /// it must not lose what it had.
    fn meet(&self, b: Brought) -> Answer {
        // Two calls at once would each see half of the other.
        let mut both = lock(&self.both);
        let theirs = match b {
            Brought::Nothing => None,
            Brought::Text(t) => Some(Thing::Text(t)),
            Brought::Picture(b) => match Thing::picture(b.clone()) {
                None => {
                    let kind = phone::picture(&b).unwrap_or("application/octet-stream");
                    return self.news(&mut both).unwrap_or_else(|| {
                        self.desk.tell(Call::Strange);
                        (kind.into(), b)
                    });
                }
                t => t,
            },
            Brought::Other(kind, b) => return self.news(&mut both).unwrap_or((kind.into(), b)),
        };
        // Somebody has closed the door in the meantime.
        if self.closed.load(SeqCst) {
            return theirs.map_or(NOTHING, Thing::answer);
        }
        let ours = self.desk.look();
        let (p, c) = (theirs.as_ref().map(Thing::print), ours.as_ref().map(Thing::print));
        let (stays, print) = match way(p.as_ref(), c.as_ref(), both.as_ref(), self.desk.fresh()) {
            Way::Same => (theirs, p),
            Way::ToPhone => {
                // Both have something new. What the phone had is not lost, only not on top.
                if theirs.as_ref().is_some_and(|t| p != *both && !self.desk.take(t, false)) {
                    return theirs.map_or(NOTHING, Thing::answer);
                }
                (ours, c)
            }
            Way::ToComputer => {
                if !theirs.as_ref().is_some_and(|t| self.desk.take(t, true)) {
                    return theirs.map_or(NOTHING, Thing::answer);
                }
                (theirs, p)
            }
        };
        let Some(stays) = stays else { return NOTHING };
        self.agree(&mut both, print);
        stays.answer()
    }
    /// This is on both clipboards from now on.
    fn agree(&self, both: &mut Option<Print>, now: Option<Print>) {
        if *both != now {
            *both = now;
            self.desk.remember(both);
        }
        self.desk.tell(Call::Met);
    }
    /// The phone has something that is of no use here. It gives it up only for what was copied here since the last call.
    fn news(&self, both: &mut Option<Print>) -> Option<Answer> {
        let ours = self.desk.look().filter(|_| !self.closed.load(SeqCst))?;
        let now = Some(ours.print());
        if *both == now || both.is_none() && !self.desk.fresh() {
            return None;
        }
        self.agree(both, now);
        Some(ours.answer())
    }

    fn guest(&self, mut s: TcpStream) -> std::io::Result<()> {
        s.set_read_timeout(Some(PATIENCE))?;
        s.set_write_timeout(Some(PATIENCE))?;
        // Whoever does not know the address gets no more time than it takes to say it.
        let until = Instant::now() + PATIENCE;
        let mut b = vec![];
        let end = loop {
            // The end may lie across two pieces.
            let from = b.len().saturating_sub(3);
            if more(&mut s, &mut b, until)? == 0 {
                return Ok(());
            }
            if let Some(i) = phone::find(&b[from..], b"\r\n\r\n") {
                break from + i;
            }
            if b.len() > HEAD {
                return reply(&mut s, "431 Request Header Fields Too Large", NOTHING);
            }
        };
        let Some(h) = Head::parse(&b[..end]) else { return reply(&mut s, "400 Bad Request", NOTHING) };
        let path = h.path.split('?').next().unwrap_or("").trim_start_matches('/').trim_end_matches('/');
        let (token, rest) = path.split_once('/').unwrap_or((path, ""));
        // The phone puts any answer on its clipboard, even an empty one that says no. Only when there is none at all does
        // it stop, and keep what it had.
        let post = h.method == "POST";
        if !same_secret(token, &self.token) {
            return if post { Ok(()) } else { reply(&mut s, "404 Not Found", NOTHING) };
        }
        let until = Instant::now() + LONGEST;
        let mut body = b.split_off(end + 4);
        match (h.method.as_str(), rest) {
            ("GET", "") => reply(&mut s, "200 OK", ("text/html; charset=utf-8".into(), page(token, self.port).into_bytes())),
            // The page asks whether the phone finds the computer by its name.
            ("GET", "ping") => reply(&mut s, "200 OK", ("text/plain".into(), b"ok".to_vec())),
            ("POST", "") => {
                if h.length.unwrap_or(0) > LARGEST {
                    return Ok(());
                }
                if h.waits {
                    s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
                }
                if h.chunked {
                    body = loop {
                        // Only at the end is it worth going through all of it.
                        if body.ends_with(b"0\r\n\r\n") {
                            match phone::unchunk(&body) {
                                Ok(Some(b)) => break b,
                                Ok(None) => {}
                                Err(_) => return Ok(()),
                            }
                        }
                        if body.len() > LARGEST + LARGEST / 8 {
                            return Ok(());
                        }
                        if more(&mut s, &mut body, until)? == 0 {
                            return Ok(());
                        }
                    };
                } else {
                    let Some(n) = h.length else { return Ok(()) };
                    while body.len() < n {
                        if more(&mut s, &mut body, until)? == 0 {
                            return Ok(());
                        }
                    }
                    body.truncate(n);
                }
                let b = brought(&h.kind, &body);
                drop(body);
                reply(&mut s, "200 OK", self.meet(b))
            }
            _ => reply(&mut s, "405 Method Not Allowed", NOTHING),
        }
    }
}

fn more(s: &mut TcpStream, b: &mut Vec<u8>, until: Instant) -> std::io::Result<usize> {
    if Instant::now() > until {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    let mut piece = [0; 32 << 10];
    let n = s.read(&mut piece)?;
    b.extend_from_slice(&piece[..n]);
    Ok(n)
}
fn reply(s: &mut TcpStream, status: &str, (kind, body): Answer) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(&body)?;
    s.shutdown(Shutdown::Write)
}

/// The name of this computer in its network, if a phone can make something of it.
fn local_name() -> Option<String> {
    let n = os::util::computer_name().to_lowercase();
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| format!("{n}.local"))
}

/// How to set up the phone, shown on the phone.
fn page(token: &str, port: u16) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let name = local_name().map_or(String::new(), |n| format!("http://{n}:{port}/{token}"));
    let lang = match language_code() {
        ours @ ("ru" | "pl") => ours,
        _ => "en",
    };
    let mut p = include_str!("phone.html").replace("%lang%", lang).replace("%name%", &name);
    for (k, t) in [
        ("%title%", tr("One clipboard")),
        ("%lead%", tr("A few minutes, once. After that a double tap on the back of the iPhone takes what you copied to the computer, or brings it from there.")),
        ("%copy%", tr("Copy the address")),
        ("%copied%", tr("Copied")),
        ("%warn%", tr("The iPhone does not find the computer by its name, so this address holds only until the router gives out another one.")),
        ("%s1%", tr("The shortcut")),
        ("%a1%", tr("Copy the address above.")),
        ("%a2%", tr("Open the Shortcuts app and make a new shortcut with “+”.")),
        ("%a3%", tr("Search for “clipboard” and add “Get Clipboard”.")),
        ("%a4%", tr("Add the action “Text” and put only the variable Clipboard into it.")),
        ("%a5%", tr("Add “If”. It should already say Text; if not, tap what is there and choose Text. The condition is “contains”, the value is ://")),
        ("%a6%", tr("Add “Get Contents of URL” and drag it between “If” and “Otherwise”. Clear its address if there is something in it, and paste yours. In its details choose the method POST, the request body Form, and add one field of the type Text: the name is text, the value is the variable Clipboard.")),
        ("%a7%", tr("Add the same action once more, between “Otherwise” and the end of the condition, with the same address, POST and Form. This one gets two fields: Text with the name text, and File with the name file. The value of both is the variable Clipboard.")),
        ("%a8%", tr("At the very bottom, below the end of the condition, add “Copy to Clipboard”. It should say If Result; if not, choose it.")),
        ("%a9%", tr("Copy a link and run the shortcut, then copy a picture and run it again. Choose “Always Allow” wherever the iPhone asks.")),
        ("%s2%", tr("The double tap")),
        ("%b1%", tr("Open Settings, Accessibility, Touch, Back Tap, Double Tap.")),
        ("%b2%", tr("Choose your shortcut at the bottom of the list.")),
        ("%s3%", tr("How to use it")),
        ("%c1%", tr("Copy on one of them, tap the back twice, paste on the other. The newer thing wins, whichever way it has to go.")),
        ("%c2%", tr("Do not show this address to anybody. Whoever is in your network and has it can read what you copy.")),
    ] {
        p = p.replace(k, &safe(t));
    }
    p
}

/// Open as long as it lives.
pub struct Door(Arc<House>);
impl Door {
    fn open(at: Ipv4Addr, k: &Kept, both: Option<Print>, desk: Box<dyn Desk>) -> std::io::Result<Door> {
        let l = TcpListener::bind((at, k.port))?;
        let port = l.local_addr()?.port();
        let house = Arc::new(House { token: k.token.clone(), port, both: Mutex::new(both), guests: AtomicUsize::new(0), closed: AtomicBool::new(false), desk });
        let h = house.clone();
        os::util::thread("phone", move || {
            for s in l.incoming() {
                if h.closed.load(SeqCst) {
                    return;
                }
                let Ok(s) = s else {
                    // Out of something; it may be there again soon.
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                };
                if !s.peer_addr().is_ok_and(|a| near(a.ip())) || h.guests.load(SeqCst) >= GUESTS {
                    continue;
                }
                h.guests.fetch_add(1, SeqCst);
                let seat = Seat(h.clone());
                os::util::thread("phone call", move || {
                    let _ = seat.0.guest(s);
                });
            }
        });
        Ok(Door(house))
    }
}
/// Free again when the call is over, however it ends.
struct Seat(Arc<House>);
impl Drop for Seat {
    fn drop(&mut self) {
        self.0.guests.fetch_sub(1, SeqCst);
    }
}
impl Drop for Door {
    fn drop(&mut self) {
        self.0.closed.store(true, SeqCst);
        // Nothing else wakes up somebody who waits for a call.
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.0.port)), Duration::from_millis(300));
    }
}

impl App {
    /// Open or close the door, as the settings say.
    pub fn answer_phone(&mut self) {
        self.dirty |= topic::VIEW;
        self.door = None;
        self.st.phone = Phone::default();
        if !self.st.cfg.feeds.phone {
            return;
        }
        // Automatic checks have no business in the network.
        let at = if self.run.hands_off { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
        let open = |k: &Kept, both| Door::open(at, k, both, Real::new(&self.link)).ok();
        let k: Kept = sealed::load(&kept());
        if k.token.len() == 32 {
            let both: Option<Print> = sealed::load(&last());
            self.st.phone.paired = both.is_some();
            // The phone knows only this address, so another one would be of no use.
            self.door = open(&k, both);
        } else {
            // Some other program may have the first few.
            self.door = (0..5).find_map(|_| {
                let k = Kept::new()?;
                let d = open(&k, None)?;
                sealed::save(&kept(), &k).is_ok().then_some(d)
            });
        }
        self.st.phone.failed = self.door.is_none();
        self.where_to_call();
    }
    /// Everybody who had the old address is out.
    pub fn new_phone(&mut self) {
        self.door = None;
        let _ = sealed::save(&kept(), &Kept::default());
        let _ = sealed::save(&last(), &None::<Print>);
        self.answer_phone();
    }
    /// The computer may have another address by now.
    pub fn where_to_call(&mut self) {
        let Some(d) = &self.door else { return };
        let now = os::net::address().map(|ip| format!("http://{ip}:{}/{}", d.0.port, d.0.token));
        if now != self.st.phone.address {
            self.st.phone.address = now;
            self.dirty |= topic::VIEW;
        }
    }
    /// Delete a picture that has just come, unless it was there before.
    fn forget_new(&mut self, p: String) {
        if !self.st.stash.items.iter().any(|i| i.face() == Some(&p)) {
            self.forget_pictures(vec![p]);
        }
    }
    pub fn called(&mut self, c: Call) {
        // It was switched off in the middle of a call.
        if self.door.is_none() {
            if let Call::Bring { kind: StashKind::Image(p), .. } = c {
                self.forget_new(p);
            }
            return;
        }
        match c {
            Call::Bring { kind, picture, put, done } => {
                let there = put.is_some();
                // Automatic checks leave the user's clipboard alone.
                let ok = self.run.hands_off || put.is_none_or(|p| p.write(self.link_host()));
                let what = if matches!(kind, StashKind::Image(_)) { tr("The picture is copied, you can paste it") } else { tr("The text is copied, you can paste it") };
                if self.remembers(if let StashKind::Text(t) = &kind { t } else { "" }) {
                    self.keep_as(kind, picture);
                } else if let StashKind::Image(p) = kind {
                    // It is on the clipboard by now, and nobody wants it kept.
                    self.forget_new(p);
                }
                let _ = done.send(ok);
                if there && ok && !self.quiet() && !self.game {
                    self.say(tr("From the iPhone"), what);
                }
            }
            Call::Met => {
                (self.st.phone.met, self.st.phone.paired) = (Some(os::util::local_now()), true);
                self.dirty |= topic::VIEW;
            }
            Call::Strange => self.say(tr("This picture cannot be read"), tr("Windows needs “HEVC Video Extensions” from the Microsoft Store for it")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer with nothing but a clipboard.
    #[derive(Default)]
    struct Toy {
        clip: Mutex<Option<Thing>>,
        kept: Mutex<Vec<String>>,
        fresh: AtomicBool,
        stuck: AtomicBool,
    }
    impl Desk for Arc<Toy> {
        fn look(&self) -> Option<Thing> {
            lock(&self.clip).clone()
        }
        fn take(&self, t: &Thing, put: bool) -> bool {
            if self.stuck.load(SeqCst) {
                return false;
            }
            if put {
                *lock(&self.clip) = Some(t.clone());
            } else if let Thing::Text(t) = t {
                lock(&self.kept).push(t.clone());
            }
            true
        }
        fn fresh(&self) -> bool {
            self.fresh.load(SeqCst)
        }
        fn tell(&self, _: Call) {}
        fn remember(&self, _: &Option<Print>) {}
    }
    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    fn open() -> (Door, Arc<Toy>) {
        // The threads of a door come and go. Without this the last one takes COM away from under the tests that draw.
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
        let toy = Arc::new(Toy::default());
        (Door::open(Ipv4Addr::LOCALHOST, &Kept { token: TOKEN.into(), port: 0 }, None, Box::new(toy.clone())).unwrap(), toy)
    }
    fn ask(d: &Door, request: &[u8]) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, d.0.port)).unwrap();
        let _ = s.write_all(request);
        let mut b = vec![];
        let _ = s.read_to_end(&mut b);
        let end = phone::find(&b, b"\r\n\r\n").unwrap_or(b.len());
        (String::from_utf8_lossy(&b[..end]).lines().next().unwrap_or("").into(), b.get(end + 4..).unwrap_or(&[]).to_vec())
    }
    fn send(d: &Door, body: &[u8]) -> Vec<u8> {
        let (status, body) = ask(d, &[format!("POST /{TOKEN} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), body].concat());
        assert_eq!(status, "HTTP/1.1 200 OK");
        body
    }
    fn on(t: &Toy) -> String {
        match lock(&t.clip).clone() {
            Some(Thing::Text(t)) => t,
            Some(Thing::Picture(p, _)) => format!("{p:?}"),
            None => String::new(),
        }
    }
    fn copy(t: &Toy, s: &str) {
        *lock(&t.clip) = Some(Thing::Text(s.into()));
        t.fresh.store(true, SeqCst);
    }

    #[test]
    fn one_tap_goes_both_ways() {
        let (d, t) = open();
        assert_eq!(send(&d, b""), b"");
        assert_eq!(send(&d, "с телефона".as_bytes()), "с телефона".as_bytes());
        assert_eq!(on(&t), "с телефона");
        // Again, by mistake.
        assert_eq!((send(&d, "с телефона".as_bytes()), on(&t)), ("с телефона".into(), "с телефона".into()));
        copy(&t, "from here");
        assert_eq!(send(&d, "с телефона".as_bytes()), b"from here");
        // The computer has not copied anything since; the phone has.
        assert_eq!((send(&d, b"next"), on(&t)), (b"next".to_vec(), "next".into()));
        // Both have: what was copied here a moment ago goes over, and the other is kept.
        copy(&t, "mine");
        assert_eq!((send(&d, b"theirs"), on(&t)), (b"mine".to_vec(), "mine".into()));
        assert_eq!(*lock(&t.kept), ["theirs"]);
    }
    #[test]
    fn the_phone_never_loses_what_it_had() {
        let (d, t) = open();
        t.stuck.store(true, SeqCst);
        assert_eq!((send(&d, b"dear"), on(&t)), (b"dear".to_vec(), String::new()));
        // It was not taken, so the next time it goes over.
        t.stuck.store(false, SeqCst);
        assert_eq!((send(&d, b"dear"), on(&t)), (b"dear".to_vec(), "dear".into()));
        // A picture that is broken.
        let broken = b"\x89PNG\r\n\x1a\nnothing";
        assert_eq!((send(&d, broken), on(&t)), (broken.to_vec(), "dear".into()));
        // Something for which there is no use here goes back, until something new is copied.
        assert_eq!((send(&d, b"%PDF\xff"), on(&t)), (b"%PDF\xff".to_vec(), "dear".into()));
        copy(&t, "new");
        assert_eq!((send(&d, b"%PDF\xff"), send(&d, b"%PDF\xff")), (b"new".to_vec(), b"%PDF\xff".to_vec()));
        // Both have something new, and that of the phone cannot be kept.
        copy(&t, "newer");
        t.stuck.store(true, SeqCst);
        assert_eq!((send(&d, b"rare"), on(&t)), (b"rare".to_vec(), "newer".into()));
    }
    #[test]
    fn pictures_go_over_and_are_known_again() {
        let (d, t) = open();
        let draw = |x: u8| Pixels { w: 200, h: 120, bgra: (0..200 * 120).flat_map(|i: u32| [(i % 200) as u8, x, (i / 200) as u8, 255]).collect() };
        let a = image::png(&draw(10)).unwrap();
        assert_eq!(send(&d, &a), a);
        assert_eq!(on(&t), "200x120");
        copy(&t, "words");
        assert_eq!(send(&d, &a), b"words");
        *lock(&t.clip) = Some(Thing::Picture(draw(90), None));
        let back = send(&d, b"words");
        assert!(image::decode(&back, 0).unwrap() == draw(90));
        assert_ne!(Thing::Picture(draw(10), None).print(), Thing::Picture(draw(90), None).print());
    }
    #[test]
    fn strangers_learn_nothing() {
        let (d, t) = open();
        copy(&t, "secret");
        for (what, status) in [
            ("GET / HTTP/1.1\r\n\r\n".to_string(), "404 Not Found"),
            (format!("GET /{} HTTP/1.1\r\n\r\n", &TOKEN[..31]), "404 Not Found"),
            (format!("DELETE /{TOKEN} HTTP/1.1\r\n\r\n"), "405 Method Not Allowed"),
            ("hello\r\n\r\n".into(), "400 Bad Request"),
        ] {
            let (s, body) = ask(&d, what.as_bytes());
            assert_eq!((s.as_str(), body.len()), (format!("HTTP/1.1 {status}").as_str(), 0));
        }
        // A phone that gets no answer keeps what it had.
        for what in ["/0123456789abcdef0123456789abcdee HTTP/1.1\r\nContent-Length: 0", &format!("/{TOKEN} HTTP/1.1"), &format!("/{TOKEN} HTTP/1.1\r\nContent-Length: 99999999999")] {
            assert_eq!(ask(&d, format!("POST {what}\r\n\r\n").as_bytes()), Default::default());
        }
        // It may be cut off before it hears why.
        assert!(ask(&d, format!("GET /{} HTTP/1.1\r\n", "a".repeat(HEAD * 4)).as_bytes()).1.is_empty());
        assert_eq!(on(&t), "secret");
        // The door is open only while it is there.
        let port = d.0.port;
        drop(d);
        std::thread::sleep(Duration::from_millis(200));
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }
    #[test]
    fn takes_a_form_in_pieces() {
        let (d, t) = open();
        let form = "--b\r\nContent-Disposition: form-data; name=\"text\"\r\n\r\npieces\r\n--b--\r\n";
        let (a, b) = form.split_at(20);
        let chunks = format!("{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len());
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, d.0.port)).unwrap();
        s.write_all(format!("POST /{TOKEN} HTTP/1.1\r\nTransfer-Encoding: chunked\r\nExpect: 100-continue\r\nContent-Type: multipart/form-data; boundary=b\r\n\r").as_bytes()).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        s.write_all(b"\n").unwrap();
        for p in chunks.as_bytes().chunks(9) {
            s.write_all(p).unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        let mut all = String::new();
        s.read_to_string(&mut all).unwrap();
        assert!(all.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK") && all.ends_with("\r\n\r\npieces"), "{all}");
        assert_eq!(on(&t), "pieces");
    }
    #[test]
    fn the_page_is_whole() {
        let (d, _t) = open();
        let (status, body) = ask(&d, format!("GET /{TOKEN} HTTP/1.1\r\n\r\n").as_bytes());
        let body = String::from_utf8(body).unwrap();
        assert!(status.ends_with("200 OK") && body.trim_end().ends_with("</html>"));
        // Every place for a text has got one.
        let left: Vec<_> = body.split('%').filter(|p| (1..9).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())).collect();
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(ask(&d, format!("GET /{TOKEN}/ping HTTP/1.1\r\n\r\n").as_bytes()).1, b"ok");
    }
}
