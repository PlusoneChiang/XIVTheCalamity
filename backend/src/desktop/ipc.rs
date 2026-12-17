use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tauri::{WebviewWindow, ipc::Channel};
use xivthecalamity::game;

use super::{Desktop, commands::dispatch_route, window::trusted_url};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Message {
    #[serde(rename = "type")]
    pub(super) kind: String,
    id: String,
    client_id: String,
    pub(super) method: Option<String>,
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) body: Value,
}

pub(super) type Key = (String, String);

impl Message {
    fn key(&self) -> Key {
        (self.client_id.clone(), self.id.clone())
    }

    pub(super) fn send(
        &self,
        channel: &Channel<Value>,
        kind: &str,
        status: u16,
        event: Option<&str>,
        data: Value,
    ) {
        let _ = channel.send(json!({"type":kind,"id":self.id,"clientId":self.client_id,"status":status,"eventType":event,"data":data}));
    }
}

pub(super) fn results_url(url: &reqwest::Url) -> bool {
    #[cfg(target_os = "windows")]
    return url.as_str() == "http://tauri.localhost/benchmark.html";
    #[cfg(not(target_os = "windows"))]
    return url.as_str() == "tauri://localhost/benchmark.html";
}

fn results_message(message: &Message) -> bool {
    match message.kind.as_str() {
        "ready" | "ack" | "release" => true,
        "request" => matches!(
            (message.method.as_deref(), message.path.as_deref()),
            (Some("GET"), Some("/api/game/benchmark/history"))
                | (Some("POST"), Some("/api/app/benchmark-report/save"))
                | (Some("POST"), Some("/api/window/close"))
        ),
        _ => false,
    }
}

#[tauri::command]
pub(super) async fn dispatch(
    window: WebviewWindow,
    state: tauri::State<'_, Arc<Desktop>>,
    message: Message,
    channel: Channel<Value>,
) -> Result<(), String> {
    if !window.url().is_ok_and(|url| match window.label() {
        "main" => trusted_url(&url),
        "benchmark-results" => results_url(&url) && results_message(&message),
        _ => false,
    }) {
        return Err("此頁面無法使用桌面 IPC".into());
    }
    let state = state.inner().clone();
    let key = message.key();
    match message.kind.as_str() {
        "ready" => message.send(&channel, "ready", 200, None, Value::Null),
        "ack" => {}
        "cancel" | "release" => {
            let matches = |candidate: &Key| {
                candidate.0 == key.0 && (message.kind == "release" || candidate.1 == key.1)
            };
            state.subscribers.lock().unwrap().retain(|k, _| !matches(k));
            for (id, flag) in state.pending.lock().unwrap().iter() {
                if matches(id) {
                    flag.store(true, Ordering::Release);
                }
            }
        }
        "stream" if message.path.as_deref() == Some("/api/events/stream") => {
            state
                .subscribers
                .lock()
                .unwrap()
                .insert(key, channel.clone());
            message.send(&channel, "event", 200, Some("open"), Value::Null);
        }
        "request" | "stream" => {
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut pending = state.pending.lock().unwrap();
                if pending.contains_key(&key) {
                    return Err("重複的 IPC 訊息識別碼".into());
                }
                pending.insert(key.clone(), cancel.clone());
            }
            let stream = message.kind == "stream";
            if stream {
                message.send(&channel, "event", 200, Some("open"), Value::Null);
            }
            tauri::async_runtime::spawn_blocking(move || {
                let result = dispatch_route(&state,&window,&message,&channel,&cancel);
                state.pending.lock().unwrap().remove(&key);
                let (status, data) = match result {
                    Ok(response) => response,
                    Err(error) => {
                        let (status,code,description) = error.downcast_ref::<game::LoginError>()
                            .map(|e| (e.status,e.code.to_owned(),e.message.clone()))
                            .unwrap_or_else(|| (500,"INTERNAL_ERROR".into(),error.to_string()));
                        if status >= 500 {
                            let _ = state.write_log("ERR", "桌面 IPC 命令執行失敗");
                        }
                        (status,json!({"success":false,"message":description,"error":{"code":code,"message":description}}))
                    }
                };
                message.send(&channel,if stream {"end"} else {"response"},status,None,data);
            }).await.map_err(|err| err.to_string())?;
        }
        _ => return Err("未知的 IPC 訊息".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_window_rejects_external_pages_and_launcher_commands() {
        assert!(!results_url(
            &reqwest::Url::parse("https://example.org/benchmark.html").unwrap()
        ));
        let mut message: Message = serde_json::from_value(json!({
            "type":"request", "clientId":"test", "id":"1", "method":"GET",
            "path":"/api/game/benchmark/history"
        }))
        .unwrap();
        assert!(results_message(&message));
        message.path = Some("/api/config".into());
        assert!(!results_message(&message));
    }
}
