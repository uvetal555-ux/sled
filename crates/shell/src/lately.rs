//! Whether Claude Code is at work. In an editor like VS Code it runs no status line, so nothing tells that its limits change; the
//! transcripts it writes do. Only their dates are looked at, never what is in them.
use std::path::Path;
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

#[cfg(test)]
mod tests {
    use super::*;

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
