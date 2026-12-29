//! Parse stock navigation records once for app tracking and the log filter.
//! The system page manager's numeric view IDs are firmware-specific. Keep
//! its records intact instead of guessing package names from those IDs.
use super::LogEntry;

pub(super) fn includes(entry: &LogEntry) -> bool {
    entry.tag.as_deref() == Some("pagemanager")
        || transition(entry).is_some()
        || page_event(entry).is_some()
}

// Firmware builds can omit the function name or append an app pointer.
// Always match the component, the full package and both state boundaries.
pub(crate) fn transition(entry: &LogEntry) -> Option<(&str, &str)> {
    if entry.tag.as_deref() != Some("qapp") {
        return None;
    }
    let msg = &entry.message;
    let (package, detail) = msg
        .strip_prefix("quickapp_state_trans: ")
        .unwrap_or(msg)
        .split_once(": [")?;
    let (from, tail) = detail.split_once("]-->[")?;
    let state = tail.split(',').next()?.strip_suffix(']')?;
    if ![from, state]
        .iter()
        .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return None;
    }
    // Spelling in the stock log.
    Some((
        package,
        if state == "forground" {
            "foreground"
        } else {
            state
        },
    ))
}

pub(crate) enum PageEvent<'a> {
    Created(&'a str),
    Destroyed(&'a str),
    Visibility(Option<&'a str>, bool),
}

fn route(name: &str) -> Option<&str> {
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

// Two stock framework log formats. Source line numbers vary by build.
pub(crate) fn page_event(entry: &LogEntry) -> Option<PageEvent<'_>> {
    let msg = &entry.message;
    match entry.tag.as_deref()? {
        "AIOTJS" => {
            let (_, detail) = msg.split_once("] ")?;
            let (action, data) = detail.split_once(" page_info:name:")?;
            let page = route(data.split_once(",component:")?.0)?;
            match action {
                "new page, new vm" => Some(PageEvent::Created(page)),
                "Page destroy" => Some(PageEvent::Destroyed(page)),
                "Page show" => Some(PageEvent::Visibility(Some(page), true)),
                "Page hide" => Some(PageEvent::Visibility(Some(page), false)),
                _ => None,
            }
        }
        "quickapp" => {
            // The app and its page emit almost identical lifecycle lines.
            // An app can be in front while the first route is still empty.
            if msg.contains("app's lifecycle") {
                return None;
            }
            if msg.ends_with("lifecycle hook function onShow executed!") {
                return Some(PageEvent::Visibility(None, true));
            }
            if msg.ends_with("lifecycle hook function onHide executed!") {
                return Some(PageEvent::Visibility(None, false));
            }
            if let Some((_, text)) = msg.split_once("new Page ") {
                Some(PageEvent::Created(route(text.split_whitespace().next()?)?))
            } else {
                let (_, text) = msg.split_once("page ")?;
                Some(PageEvent::Destroyed(route(
                    text.split_once("'s onDestroyed")?.0,
                )?))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::console::{LogSource, parse};

    #[test]
    fn combine_system_views_and_framework_routes_in_log_order() -> anyhow::Result<()> {
        let data = b"[12/28 20:50:11] [40] [INFO] [ap] [pagemanager] on_ui_create: create view 0x3c825570:{90, 0}
[12/28 20:50:11] [40] [INFO] [ap] [qapp] demo.pad: [toFG]-->[forground]
[12/28 20:50:11] [71] [INFO] [ap] [quickapp] new Page pages/index
[12/28 20:50:11] [71] [INFO] [ap] [quickapp] other console message
Uncaught Error: example
[12/28 20:50:11] [72] [INFO] [ap] [other] demo.pad: [toFG]-->[forground]
[12/28 20:50:12] [72] [INFO] [ap] [AIOTJS] [show:91] Page show page_info:name:pages/stats,component:card
[12/28 20:50:16] [40] [INFO] [ap] [pagemanager] on_ui_destroy: delete view 0x3c825570:{90, 0}";
        let entries = parse(data, LogSource::Navigation, 10, false)?;
        let tags: Vec<_> = entries.iter().filter_map(|e| e.tag.as_deref()).collect();
        assert_eq!(
            tags,
            ["pagemanager", "qapp", "quickapp", "AIOTJS", "pagemanager"]
        );
        assert_eq!(parse(data, LogSource::Quickapp, 10, false)?.len(), 4);
        assert_eq!(parse(data, LogSource::System, 10, false)?.len(), 7);
        let errors = parse(data, LogSource::Quickapp, 1, true)?;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.ends_with("Uncaught Error: example"));
        Ok(())
    }
}
