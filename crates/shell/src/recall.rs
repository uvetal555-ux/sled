//! What the search in Start finds besides apps, files and settings: what was copied.
use crate::state::*;
use crate::ui::g;
use crate::views::clips::{about, title};
use smooth_core::i18n::tr;
use smooth_core::stash::{Sort, StashItem, StashKind};

/// So few that they never push out what somebody is more likely to look for.
const CLIPS: usize = 3;
/// Above files (60) and below everything that fits by its name.
const SCORE: i32 = 64;

pub fn hits(st: &State, query: &str) -> Vec<Hit> {
    // Almost every text has one or two given letters in it.
    if query.chars().count() < 3 {
        return vec![];
    }
    let found = st.stash.find(query, Sort::All);
    found.iter().filter_map(|id| st.stash.get(*id)).take(CLIPS).zip(0..).map(|(i, n)| clip(i, SCORE - n)).collect()
}

/// Its sign is a glyph and not a file: what has the icon of a file is replaced whenever the search for files answers.
fn clip(i: &StashItem, score: i32) -> Hit {
    let glyph = match &i.kind {
        StashKind::Text(_) if i.link().is_some() => g::LINK,
        StashKind::Text(_) => g::TEXT,
        StashKind::Code { .. } => g::KEY,
        StashKind::Files(_) => g::FOLDER,
        StashKind::Image(_) => g::PICTURE,
    };
    let mut more = vec![(g::COPY, tr("Only copy"), Act::StashCopy(i.id))];
    match &i.kind {
        StashKind::Image(p) => more.push((g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))),
        StashKind::Files(f) => more.extend(f.first().map(|f| (g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())))),
        StashKind::Text(_) => more.extend(i.link().map(|l| (g::GLOBE, tr("Open link"), Act::Url(l.into())))),
        StashKind::Code { .. } => {}
    }
    Hit { title: title(i), sub: about(i), icon: IconRef::Glyph(glyph), act: Act::Paste(i.id), kind: tr("Clipboard"), more, score }
}

/// What Enter does with it.
pub fn verb(h: Option<&Hit>) -> &'static str {
    match h.map(|h| &h.act) {
        Some(Act::Paste(_)) => tr("Paste"),
        _ => tr("Open"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{refresh, results};
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = vec![smooth_platform::apps::App { id: "harbour".into(), name: "Harbour".into(), ..Default::default() }];
        for n in 0..5 {
            st.stash.push(StashKind::Text(format!("The harbour office, room {n}")), n, None);
        }
        st.stash.push(StashKind::Text("https://harbour.example/map".into()), 9, None);
        st
    }
    fn pasted(v: &[Hit]) -> usize {
        v.iter().filter(|h| matches!(h.act, Act::Paste(_))).count()
    }
    #[test]
    fn copied_things_are_found_after_the_app() {
        let st = state();
        let v = results(&st, "harbour");
        assert!(matches!(&v[0].act, Act::Launch(id) if id == "harbour"));
        assert_eq!(pasted(&v), CLIPS);
        // The newest first, and a link can be opened as well.
        assert_eq!(v[1].title, "harbour.example/map");
        assert!(v[1].more.iter().any(|m| matches!(&m.2, Act::Url(u) if u.ends_with("/map"))));
        assert_eq!((verb(v.first()), verb(v.get(1)), verb(None)), ("Open", "Paste", "Open"));
        assert_eq!(pasted(&results(&st, "office 3")), 1);
        assert_eq!(pasted(&results(&st, "ha")), 0);
    }
    #[test]
    fn they_do_not_pile_up() {
        let st = state();
        let before = results(&st, "harbour");
        assert_eq!(refresh(&st, "harbour", &before).len(), before.len());
    }
}
