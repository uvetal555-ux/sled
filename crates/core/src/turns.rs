//! Whose turn it is in a conversation with Claude Code, from the end of the file it writes down. Only the kinds of the entries are
//! looked at, never what was said.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Claude is at it.
    Works,
    /// It has answered.
    Done,
    /// Somebody has interrupted it, or it got no answer itself.
    Stopped,
}

/// What an interrupted conversation goes on with, and what commands leave that Claude never sees.
const INTERRUPTED: &str = "[Request interrupted";
const LOCAL: [&str; 2] = ["<local-command", "<command-name>"];

/// From the last lines of the file. The first of them may have been cut off. `None`: there is no telling.
pub fn turn(tail: &str) -> Option<Turn> {
    tail.lines().rev().filter(|l| l.contains("\"role\"")).find_map(|l| said(&serde_json::from_str(l).ok()?))
}
fn said(v: &Value) -> Option<Turn> {
    let is = |k: &str| v.get(k).and_then(Value::as_bool) == Some(true);
    if is("isMeta") || is("isSidechain") || is("isCompactSummary") {
        return None;
    }
    let m = v.get("message")?;
    match v.get("type")?.as_str()? {
        _ if is("isApiErrorMessage") => Some(Turn::Stopped),
        "assistant" if asks(m) => Some(Turn::Stopped),
        "assistant" => Some(match m.get("stop_reason").and_then(Value::as_str) {
            // Without a reason there is more to come.
            None | Some("tool_use" | "pause_turn") => Turn::Works,
            Some(_) => Turn::Done,
        }),
        "user" => {
            let c = m.get("content")?;
            let begins = |with: &str| c.as_str().or_else(|| c.pointer("/0/text")?.as_str()).is_some_and(|t| t.starts_with(with));
            if LOCAL.iter().any(|l| begins(l)) {
                return None;
            }
            Some(if begins(INTERRUPTED) { Turn::Stopped } else { Turn::Works })
        }
        _ => None,
    }
}
/// Whether it has called for what only somebody at the computer can answer.
fn asks(m: &Value) -> bool {
    let all = m.get("content").and_then(Value::as_array);
    all.is_some_and(|c| c.iter().filter_map(|b| b.get("name")?.as_str()).any(|n| matches!(n, "AskUserQuestion" | "ExitPlanMode")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: &str = r#"{"type":"user","message":{"role":"user","content":"do it"}}"#;
    const TOOL: &str = r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use"}]}}"#;
    const RESULT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"[Request interrupted"}]}}"#;
    const ANSWER: &str = r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"done"}]}}"#;

    fn after(lines: &[&str]) -> Option<Turn> {
        turn(&lines.join("\n"))
    }
    #[test]
    fn knows_whose_turn_it_is() {
        assert_eq!(after(&[ASKED]), Some(Turn::Works));
        assert_eq!(after(&[ASKED, TOOL]), Some(Turn::Works));
        assert_eq!(after(&[ASKED, TOOL, RESULT]), Some(Turn::Works), "what a tool says is no interruption");
        assert_eq!(after(&[ASKED, TOOL, RESULT, ANSWER]), Some(Turn::Done));
        assert_eq!(after(&[ANSWER, ASKED]), Some(Turn::Works), "and on it goes");
        let partial = TOOL.replace("\"tool_use\",\"content\"", "null,\"content\"");
        assert_eq!(after(&[ANSWER, &partial]), Some(Turn::Works));
    }
    #[test]
    fn looks_past_what_is_no_part_of_the_conversation() {
        let notes = [
            r#"{"type":"cost-state","cost":1}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"x"}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","stop_reason":"tool_use"}}"#,
            r#"{"type":"user","message":{"role":"user","content":"<local-command-stdout>ok</local-command-stdout>"}}"#,
            r#"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"so far"}}"#,
            r#"{"type":"api-request-blob","message":{"role":"user","content":"x"}}"#,
        ];
        assert_eq!(after(&[&[ANSWER], &notes[..]].concat()), Some(Turn::Done));
        assert_eq!(after(&notes), None);
        // The beginning of what was read is in the middle of a line.
        assert_eq!(after(&[&TOOL[30..], ANSWER]), Some(Turn::Done));
        assert_eq!((after(&[&TOOL[30..]]), turn(""), turn("nope")), (None, None, None));
    }
    #[test]
    fn an_interruption_is_no_answer() {
        for stopped in [
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#,
            r#"{"type":"assistant","isApiErrorMessage":true,"message":{"role":"assistant","stop_reason":"stop_sequence"}}"#,
        ] {
            assert_eq!(after(&[ASKED, TOOL, stopped]), Some(Turn::Stopped));
        }
        // Neither is a question. The reply to it lets Claude go on.
        let question = TOOL.replace(r#"{"type":"tool_use"}"#, r#"{"type":"tool_use","name":"AskUserQuestion"}"#);
        assert_eq!((after(&[ASKED, &question]), after(&[ASKED, &question, RESULT])), (Some(Turn::Stopped), Some(Turn::Works)));
    }
}
