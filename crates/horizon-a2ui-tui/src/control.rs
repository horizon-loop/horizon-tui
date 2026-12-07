//! Host control lines: what a host says beside A2UI on stdin, one `{"version":"1.0","<name>":{…}}` per line. None of
//! them reach the A2UI engine, so its validation stays strict.

use horizon_a2ui_core::serde_json::Value;
use horizon_tui::markdown::Mark;
use horizon_tui::widgets::AskState;

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// Focus a surface (its first focusable) or one component in it, and scroll it into view.
    Focus {
        surface: String,
        component: Option<String>,
    },
    /// A desktop notification (OSC 9 and 777), and the bell with `--bell`.
    Notify {
        title: String,
        body: String,
    },
    /// One host line above the key bar; `None` clears it.
    Status(Option<String>),
    Fold {
        surface: String,
        folded: bool,
    },
    ReadOnly {
        surface: String,
        read_only: bool,
    },
    /// Keep a surface at the bottom while the others scroll above it (`at: "bottom"`), or release it.
    Pin {
        surface: String,
        bottom: bool,
    },
    /// Move a surface before another (or to the end without `before`).
    Place {
        surface: String,
        before: Option<String>,
    },
    /// Put text on the clipboard (OSC 52).
    Copy(String),
    /// Move an asked element's marker: sent, answered, or cleared.
    AskState {
        surface: String,
        component: String,
        value: Option<String>,
        state: Option<AskState>,
    },
    /// A card's eyebrow, the row above it as bluedoc's web feed draws it: its kind in caps, a badge, the time.
    /// Empty `kind` and `when` with no badge clear it.
    Meta {
        surface: String,
        kind: String,
        badge: Option<(String, String)>,
        when: String,
    },
    /// Mark ranges of a Markdown component's text.
    Marks {
        surface: String,
        component: String,
        marks: Vec<Mark>,
    },
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

/// The control in a line, if it is one; `Err` names what is wrong with a control line.
pub fn parse(line: &Value) -> Option<Result<Control, String>> {
    let obj = line.as_object()?;
    let (name, body) = obj.iter().find(|(k, _)| k.as_str() != "version")?;
    let surface = || s(body, "surfaceId").ok_or_else(|| format!("{name}: surfaceId is missing"));
    let parsed = match name.as_str() {
        "focus" => surface().map(|surface| Control::Focus { surface, component: s(body, "componentId") }),
        "notify" => Ok(Control::Notify {
            title: s(body, "title").unwrap_or_default(),
            body: s(body, "body").unwrap_or_default(),
        }),
        "status" => Ok(Control::Status(s(body, "text").filter(|t| !t.is_empty()))),
        "fold" => surface().map(|surface| Control::Fold {
            surface,
            folded: body.get("folded").and_then(Value::as_bool).unwrap_or(true),
        }),
        "readOnly" => surface().map(|surface| Control::ReadOnly {
            surface,
            read_only: body.get("readOnly").and_then(Value::as_bool).unwrap_or(true),
        }),
        "pin" => surface().map(|surface| Control::Pin { surface, bottom: s(body, "at").as_deref() == Some("bottom") }),
        "place" => surface().map(|surface| Control::Place { surface, before: s(body, "before") }),
        "copy" => Ok(Control::Copy(s(body, "text").unwrap_or_default())),
        "askState" => surface().and_then(|surface| {
            let component = s(body, "componentId").ok_or("askState: componentId is missing")?;
            let state = match s(body, "state").as_deref() {
                Some("asked") => Some(AskState::Asked),
                Some("sent") => Some(AskState::Sent),
                Some("answered") => Some(AskState::Answered),
                None | Some("") => None,
                Some(other) => return Err(format!("askState: unknown state {other:?}")),
            };
            Ok(Control::AskState { surface, component, value: s(body, "value"), state })
        }),
        "meta" => surface().map(|surface| Control::Meta {
            surface,
            kind: s(body, "kind").unwrap_or_default(),
            badge: s(body, "badge")
                .filter(|b| !b.is_empty())
                .map(|b| (b, s(body, "badgeTone").unwrap_or_else(|| "accent".into()))),
            when: s(body, "when").unwrap_or_default(),
        }),
        "marks" => surface().and_then(|surface| {
            let component = s(body, "componentId").ok_or("marks: componentId is missing")?;
            let marks = body
                .get("marks")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|m| Some(Mark { id: s(m, "id")?, text: s(m, "text")? })).collect())
                .unwrap_or_default();
            Ok(Control::Marks { surface, component, marks })
        }),
        _ => return None,
    };
    Some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_a2ui_core::serde_json::json;

    #[test]
    fn parses_controls_and_leaves_a2ui_alone() {
        let c = parse(&json!({"version": "1.0", "pin": {"surfaceId": "compose", "at": "bottom"}}));
        assert_eq!(c, Some(Ok(Control::Pin { surface: "compose".into(), bottom: true })));
        let c =
            parse(&json!({"version": "1.0", "askState": {"surfaceId": "c1", "componentId": "go", "state": "sent"}}));
        assert!(matches!(c, Some(Ok(Control::AskState { state: Some(AskState::Sent), .. }))));
        let c = parse(
            &json!({"version": "1.0", "meta": {"surfaceId": "c1", "kind": "Go-ahead", "badge": "New", "when": "3 min"}}),
        );
        assert_eq!(
            c,
            Some(Ok(Control::Meta {
                surface: "c1".into(),
                kind: "Go-ahead".into(),
                badge: Some(("New".into(), "accent".into())),
                when: "3 min".into()
            }))
        );
        assert!(parse(&json!({"version": "1.0", "createSurface": {"surfaceId": "x"}})).is_none());
        assert!(matches!(parse(&json!({"version": "1.0", "focus": {}})), Some(Err(_))));
    }
}
