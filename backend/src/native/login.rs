use super::{
    accounts,
    origin::{self, PAGE},
};
use base64::Engine;
use cpui::Ui;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use wry::{WebView, WebViewBuilder};
use xivthecalamity::{config, game};

fn allowed(url: &str) -> bool {
    url == PAGE
        || url == "about:blank"
        || reqwest::Url::parse(url).is_ok_and(|u| {
            u.scheme() == "https"
                && u.host_str() == Some("www.google.com")
                && u.username().is_empty()
                && u.password().is_none()
                && u.port().is_none()
                && matches!(
                    u.path(),
                    "/recaptcha/enterprise/anchor" | "/recaptcha/enterprise/bframe"
                )
        })
}

pub(super) const SESSION_TTL: Duration = Duration::from_secs(3 * 3600);

pub struct Subscription {
    pub email: String,
    pub session: String,
    pub expires: Instant,
    pub kind: i64,
    pub remain: i64,
    pub storage_warning: Option<String>,
}
pub type ResultMessage = Result<Subscription, String>;

fn authenticate(payload: &Value) -> ResultMessage {
    let result = game::login_client().and_then(|client| game::login(&client, payload));
    match result {
        Ok(data) => Ok(Subscription {
            email: payload["local"]["email"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            storage_warning: None,
            session: data["sessionId"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && *s != "0")
                .ok_or("登入工作階段無效")?
                .to_owned(),
            expires: Instant::now() + SESSION_TTL,
            kind: data["subscriptionType"].as_i64().unwrap_or(-1),
            remain: data["remain"].as_i64().unwrap_or(0),
        }),
        Err(err) => Err(err
            .downcast_ref::<game::LoginError>()
            .map(|e| e.message.clone())
            .unwrap_or_else(|| "無法建立登入連線。".into())),
    }
}

#[derive(Default)]
pub struct Login {
    pub result: Option<Receiver<ResultMessage>>,
    pub busy: Rc<Cell<bool>>,
    replies: Option<Receiver<Value>>,
    root: PathBuf,
    pub locked: Rc<Cell<bool>>,
    pub selection: Rc<Cell<Option<String>>>,
    pub accounts_ready: Rc<Cell<bool>>,
}

impl Login {
    pub fn poll(&self, view: Option<&WebView>) -> bool {
        let (Some(view), Some(replies)) = (view, self.replies.as_ref()) else {
            return false;
        };
        let mut switched = false;
        for mut message in replies.try_iter() {
            if let Some(profile) = message["value"]["profile"].as_str()
                && config::active(&self.root).as_deref().ok() != Some(profile)
            {
                if self.locked.get() {
                    message = json!({"id":message["id"],"error":"目前正在準備或執行遊戲，稍後再切換帳號。"});
                } else if config::switch(&self.root, profile).is_ok() {
                    switched = true;
                } else {
                    message = json!({"id":message["id"],"error":"找不到帳號綁定的設定檔。"});
                }
            }
            let _ = view.evaluate_script(&format!(
                "if(window===window.top && location.href==='{PAGE}') window.accountReply({message})"
            ));
        }
        switched
    }

    pub fn build(
        &mut self,
        ui: &Ui<'_>,
        builder: WebViewBuilder<'_>,
        ready: Rc<Cell<bool>>,
        root: &Path,
    ) -> anyhow::Result<WebView> {
        let (tx, rx) = mpsc::channel();
        self.result = Some(rx);
        let busy = self.busy.clone();
        let wake = ui.waker();
        let selection = self.selection.clone();
        let accounts_ready = self.accounts_ready.clone();
        let (reply, replies) = mpsc::channel();
        self.replies = Some(replies);
        let root = root.to_owned();
        self.root = root.clone();
        const HTML: &str = include_str!("card.html");
        // WebKitGTK can report the top-level URL for messages from embedded frames.
        let mut bytes = [0; 24];
        getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("無法初始化登入卡片"))?;
        let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        let view = origin::builder(builder, HTML)
            .with_incognito(true)
            .with_initialization_script(format!(
                "if (window === window.top && location.href === '{PAGE}') window.cardKey='{token}';"
            ))
            .with_navigation_handler(|url| allowed(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                if *request.uri() != PAGE || request.body().len() > 65536 {
                    return;
                }
                let Some(body) = request.body().strip_prefix(&token) else {
                    return;
                };
                if body == "ready" {
                    ready.set(true);
                    wake.wake();
                    return;
                }
                if !ready.get() || busy.get() {
                    return;
                }
                if body == "accounts-ready" {
                    accounts_ready.set(true);
                    wake.wake();
                    return;
                }
                let Ok(payload) = serde_json::from_str::<Value>(body) else {
                    return;
                };
                if let Some(email) = payload["selection"].as_str() {
                    selection.set(Some(email.to_owned()));
                    wake.wake();
                    return;
                }
                if let (Some(id), Some(op)) = (payload["id"].as_u64(), payload["op"].as_str()) {
                    if !matches!(op, "list" | "select" | "otp" | "delete") {
                        return;
                    }
                    let op = op.to_owned();
                    let (root, reply, wake) = (root.clone(), reply.clone(), wake.clone());
                    thread::spawn(move || {
                        let outcome = accounts::dispatch(&root, &op, &payload);
                        let message = match outcome {
                            Ok(value) => json!({"id":id,"value":value}),
                            Err(_) => json!({"id":id,"error":"無法操作已儲存的帳號。請確認帳號檔案、設定檔與加密金鑰有效。"})
                        };
                        let _ = reply.send(message);
                        wake.wake();
                    });
                    return;
                }
                busy.set(true);
                let (tx, wake, root) = (tx.clone(), wake.clone(), root.clone());
                thread::spawn(move || {
                    let mut result = authenticate(&payload);
                    if let Ok(info) = &mut result
                        && accounts::after_login(&root, &payload["local"]).is_err()
                    {
                        info.storage_warning = Some("登入成功，無法儲存帳號偏好。".into());
                    }
                    let _ = tx.send(result);
                    wake.wake();
                });
            })
            .build_as_child(ui)?;
        origin::finish(&view, HTML)?;
        Ok(view)
    }
}

#[test]
fn navigation_is_restricted() {
    assert!(allowed(PAGE));
    assert!(allowed(
        "https://www.google.com/recaptcha/enterprise/anchor?k=example"
    ));
    for url in [
        "xivtc://xivthecalamity.ffxiv.com.tw/settings.html",
        "https://www.google.com/",
        "https://www.google.com.example.com/recaptcha/enterprise/anchor",
        "xivtc://example.com/login.html",
    ] {
        assert!(!allowed(url))
    }
}
