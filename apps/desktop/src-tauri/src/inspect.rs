use emulator::WidgetTree;
use std::sync::Mutex;
use tokio::sync::oneshot;

// The inspector has one explicit wait. A late cancel belongs to its own request.
static WAIT: Mutex<Option<(String, oneshot::Sender<()>)>> = Mutex::new(None);

#[tauri::command]
pub fn cancel_widget_wait(request: String) {
    let mut wait = WAIT.lock().unwrap();
    if wait.as_ref().is_some_and(|(id, _)| *id == request) {
        wait.take();
    }
}

#[tauri::command]
pub async fn widget_tree(
    token: String,
    request: String,
    text: Option<String>,
    after: Option<String>,
) -> Result<WidgetTree, String> {
    let session = crate::session(&token)?;
    if text.is_none() && after.is_none() {
        return session
            .inspect()
            .await
            .map_err(|error| format!("{error:#}"));
    }

    let (stop, cancelled) = oneshot::channel();
    *WAIT.lock().unwrap() = Some((request.clone(), stop));
    let result = tokio::select! {
        _ = cancelled => Err("已取消等待".to_owned()),
        tree = session.wait_for_widgets(text.as_deref(), after.as_deref()) => {
            tree.map_err(|error| format!("{error:#}"))
        }
    };
    cancel_widget_wait(request);
    result
}
