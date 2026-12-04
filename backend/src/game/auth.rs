use std::{fmt, time::Duration};

use anyhow::Result;
use reqwest::{blocking::Client, header::USER_AGENT};
use serde_json::{Value, json};

const BASE_URL: &str = "https://user.ffxiv.com.tw/api/login/";
const AGENT: &str = "Mozilla/5.0 (XIVTheCalamity/1.0)";

#[derive(Debug)]
pub struct LoginError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl LoginError {
    fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    fn rejected(message: impl Into<String>) -> Self {
        Self::new(401, "AUTH_FAILED", message)
    }
}

impl fmt::Display for LoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for LoginError {}

fn checked_login_payload(body: &Value) -> Result<Value> {
    let field = |name| {
        body.get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| LoginError::new(400, "VALIDATION_FAILED", "缺少登入所需欄位。"))
    };

    let (email, password, otp, token) = (
        field("email")?,
        field("password")?,
        field("otp")?,
        field("recaptchaToken")?,
    );
    if otp.len() != 6 || !otp.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(LoginError::new(400, "AUTH_INVALID_OTP", "OTP 必須為六位數字。").into());
    }
    Ok(json!({ "email": email, "password": password, "code": otp, "token": token }))
}

fn post(client: &Client, endpoint: &str, payload: &Value) -> Result<Value> {
    // 每次要求皆有限時，前端提供的驗證資料只送到固定的官方端點。
    let response = client
        .post(format!("{BASE_URL}{endpoint}"))
        .header(USER_AGENT, AGENT)
        .timeout(Duration::from_secs(30))
        .json(payload)
        .send()
        .map_err(|_| LoginError::new(503, "NETWORK_ERROR", "無法連線到驗證伺服器。"))?;

    let status = response.status();
    let data: Value = response.json().map_err(|_| {
        if status.is_success() {
            LoginError::new(500, "INTERNAL_ERROR", "驗證伺服器回傳的格式有誤。")
        } else {
            LoginError::rejected("驗證伺服器拒絕登入。")
        }
    })?;
    let reason = [
        "error",
        "errMsg",
        "errorMessage",
        "errorMsg",
        "err",
        "message",
    ]
    .iter()
    .find_map(|key| {
        data.get(*key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
    });

    if let Some(reason) = reason {
        return Err(LoginError::rejected(reason).into());
    }
    if !status.is_success() || !data.is_object() {
        return Err(LoginError::rejected("驗證伺服器拒絕登入。").into());
    }
    Ok(data)
}

fn required<'a>(data: &'a Value, field: &str, message: &'static str) -> Result<&'a str> {
    Ok(data
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| LoginError::rejected(message))?)
}

pub fn login_client() -> Result<Client> {
    // Rust 的預設轉址會重送保留方法的要求，避免將登入表單送往其他主機。
    Ok(Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?)
}

pub fn login(client: &Client, body: &Value) -> Result<Value> {
    let payload = checked_login_payload(body)?;
    let first = post(client, "launcherLogin", &payload)?;
    let token = required(&first, "token", "驗證伺服器未回傳登入憑證。")?;
    let second = post(client, "launcherSession", &json!({ "token": token }))?;
    Ok(json!({
        "sessionId": required(&second, "sessionId", "驗證伺服器未回傳工作階段。")?,
        "remain": first.get("remain").and_then(Value::as_i64).unwrap_or(0),
        "subscriptionType": first.get("sub").and_then(Value::as_i64).unwrap_or(0),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_frontend_fields_to_official_payload() {
        let request = json!({
            "email": "6162", "password": "6364", "otp": "012345", "recaptchaToken": "token",
        });
        assert_eq!(
            checked_login_payload(&request).unwrap(),
            json!({
                "email": "6162", "password": "6364", "code": "012345", "token": "token",
            })
        );
        let mut invalid = request;
        invalid["otp"] = json!("12345");
        let error = checked_login_payload(&invalid).unwrap_err();
        assert_eq!(
            error.downcast_ref::<LoginError>().unwrap().code,
            "AUTH_INVALID_OTP"
        );
    }
}
