use std::{fmt, time::Duration};

use anyhow::Result;
use reqwest::{StatusCode, blocking::Client, header::USER_AGENT};
use serde_json::{Value, json};

const BASE_URL: &str = "https://user.ffxiv.com.tw/api/login/";
const AGENT: &str = "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Orbit/1.0)";

#[derive(Debug)]
pub struct LoginError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, serde::Serialize)]
struct ResponseDetails {
    step: Step,
    message: Option<String>,
    details: Vec<String>,
}

impl LoginError {
    fn new(status: u16, code: &'static str) -> Self {
        Self {
            status,
            code,
            message: code.to_owned(),
        }
    }

    // Keep response metadata separate from the public three-field error.
    pub fn payload(err: &anyhow::Error) -> Option<Value> {
        let error = err.downcast_ref::<Self>()?;
        let mut data = err
            .downcast_ref::<ResponseDetails>()
            .map(|details| json!(details))
            .unwrap_or_else(|| json!({}));
        data["status"] = json!(error.status);
        data["code"] = json!(error.code);
        Some(data)
    }

    fn transport(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::new(504, "AUTH_TIMEOUT")
        } else {
            Self::new(503, "NETWORK_ERROR")
        }
    }
}

impl fmt::Display for LoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for LoginError {}

impl fmt::Display for ResponseDetails {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} response ({} details)",
            self.step,
            self.details.len()
        )
    }
}

impl std::error::Error for ResponseDetails {}

fn checked_login_payload(body: &Value) -> Result<Value> {
    let field = |name| {
        body.get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| LoginError::new(400, "VALIDATION_FAILED"))
    };

    let (email, password, otp, token) = (
        field("email")?,
        field("password")?,
        field("otp")?,
        field("recaptchaToken")?,
    );
    if otp.len() != 6 || !otp.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(LoginError::new(400, "AUTH_INVALID_OTP").into());
    }
    Ok(json!({ "email": email, "password": password, "code": otp, "token": token }))
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Login,
    Session,
}

impl Step {
    fn field(self) -> &'static str {
        match self {
            Self::Login => "token",
            Self::Session => "sessionId",
        }
    }
}

fn post(client: &Client, step: Step, payload: &Value) -> Result<Value> {
    let endpoint = match step {
        Step::Login => "launcherLogin",
        Step::Session => "launcherSession",
    };
    // 每次要求皆有限時，前端提供的驗證資料只送到固定的官方端點。
    let response = client
        .post(format!("{BASE_URL}{endpoint}"))
        .header(USER_AGENT, AGENT)
        .timeout(Duration::from_secs(30))
        .json(payload)
        .send()
        .map_err(LoginError::transport)?;

    let status = response.status();
    let bytes = response.bytes().map_err(LoginError::transport)?;
    parse_response(step, status, &bytes)
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

const ERROR_MESSAGES: [&str; 4] = ["errMsg", "errorMessage", "errorMsg", "err"];

fn error_detail(data: &Value, step: Step) -> ResponseDetails {
    let scalar = |value: &Value| match value {
        Value::Number(n) => Some(n.to_string()),
        _ => text(value).map(str::to_owned),
    };
    let error = &data["error"];
    let message = ERROR_MESSAGES
        .into_iter()
        .chain(["message", "msg"])
        .find_map(|key| text(&error[key]).or_else(|| text(&data[key])));
    let primary = scalar(error);
    let code = [&error["code"], &data["errorCode"], &data["code"]]
        .into_iter()
        .find_map(scalar);
    let mut err = ResponseDetails {
        step,
        message: message.or_else(|| text(error)).map(str::to_owned),
        details: Vec::new(),
    };
    for detail in [primary, code].into_iter().flatten() {
        if Some(&detail) != err.message.as_ref() && !err.details.contains(&detail) {
            err.details.push(detail);
        }
    }
    err
}

fn parse_response(step: Step, status: StatusCode, bytes: &[u8]) -> Result<Value> {
    // 官方兩階段回應都先檢查 error。只有失敗時才把 message 當成錯誤說明。
    let data = serde_json::from_slice::<Value>(bytes).unwrap_or(Value::Null);
    let rejected = data.get("error").is_some()
        || data["success"] == false
        || ERROR_MESSAGES.iter().any(|key| text(&data[*key]).is_some());
    let valid = text(&data[step.field()]).is_some_and(|s| s != "0");
    if status.is_success() && !rejected && valid {
        return Ok(data);
    }

    let code = match status.as_u16() {
        408 | 504 => "AUTH_TIMEOUT",
        429 => "AUTH_RATE_LIMITED",
        500..=599 => "AUTH_UNAVAILABLE",
        200..=299 if !rejected => "AUTH_INVALID_RESPONSE",
        _ => "AUTH_FAILED",
    };
    let details = error_detail(&data, step);
    let err = LoginError {
        status: status.as_u16(),
        code,
        message: details.message.as_deref().unwrap_or(code).to_owned(),
    };
    Err(anyhow::Error::new(details).context(err))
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
    let first = post(client, Step::Login, &payload)?;
    let second = post(client, Step::Session, &json!({ "token": first["token"] }))?;
    Ok(json!({
        "sessionId": second["sessionId"],
        "remain": first.get("remain").and_then(Value::as_i64).unwrap_or(0),
        "subscriptionType": first.get("sub").and_then(Value::as_i64).unwrap_or(0),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_error_field_takes_precedence_even_with_empty_values() {
        for step in [Step::Login, Step::Session] {
            let mut data = json!({"token":"test-token","sessionId":"test-session"});
            let parse =
                |body: &Value| parse_response(step, StatusCode::OK, body.to_string().as_bytes());
            assert!(parse(&data).is_ok());
            for value in [Value::Null, json!(false), json!(""), json!("  "), json!(0)] {
                data["error"] = value;
                let err = parse(&data).unwrap_err();
                let payload = LoginError::payload(&err).unwrap();
                assert_eq!(payload["code"], "AUTH_FAILED");
                assert_eq!(payload["step"], json!(step));
                assert!(payload["message"].is_null());
                assert!(!payload.to_string().contains("test-"));
            }
        }
    }

    #[test]
    fn public_error_displays_message_without_replacing_localized_fallbacks() {
        let error = LoginError {
            status: 400,
            code: "VALIDATION_FAILED",
            message: "Missing field".to_owned(),
        };
        assert_eq!(error.to_string(), error.message);
        let invalid = checked_login_payload(&json!({})).unwrap_err();
        assert_eq!(
            LoginError::payload(&invalid),
            Some(json!({"status":400,"code":"VALIDATION_FAILED"}))
        );
    }

    #[test]
    fn both_steps_prioritize_official_error_over_credentials() {
        for step in [Step::Login, Step::Session] {
            let mut data =
                json!({"token":"test-token","sessionId":"test-session","message":"請稍後再試"});
            let parse =
                |data: &Value| parse_response(step, StatusCode::OK, data.to_string().as_bytes());
            assert!(parse(&data).is_ok());
            for error in [
                json!(123),
                json!("E123"),
                json!({"code":123,"message":"請稍後再試"}),
            ] {
                data["error"] = error;
                let err = parse(&data).unwrap_err();
                let payload = LoginError::payload(&err).unwrap();
                assert!(payload["details"].to_string().contains("123"));
                assert_eq!(payload["message"], "請稍後再試");
                assert_eq!(payload["step"], json!(step));
                assert!(!payload.to_string().contains("test-"));
                assert_eq!(err.to_string(), "請稍後再試");
            }
        }
    }

    #[test]
    fn failed_http_status_survives_invalid_bodies() {
        for (status, code) in [
            (429, "AUTH_RATE_LIMITED"),
            (503, "AUTH_UNAVAILABLE"),
            (504, "AUTH_TIMEOUT"),
            (403, "AUTH_FAILED"),
        ] {
            let err = parse_response(
                Step::Login,
                StatusCode::from_u16(status).unwrap(),
                b"<html>unexpected</html>",
            )
            .unwrap_err();
            let payload = LoginError::payload(&err).unwrap();
            assert_eq!(payload["status"], status);
            assert_eq!(payload["code"], code);
            assert!(payload["message"].is_null());
        }
        let err = parse_response(
            Step::Session,
            StatusCode::FORBIDDEN,
            br#"{"error":"rejected","sessionId":"unused"}"#,
        )
        .unwrap_err();
        let err = err.downcast_ref::<LoginError>().unwrap();
        assert_eq!(err.message, "rejected");
        assert_eq!(err.status, 403);
    }

    #[test]
    fn invalid_or_missing_credentials_never_advance() {
        for step in [Step::Login, Step::Session] {
            for body in [
                "",
                "null",
                "[]",
                "{}",
                r#"{"token":"   ","sessionId":"0"}"#,
                r#"{"token":"0","sessionId":"  "}"#,
            ] {
                let err = parse_response(step, StatusCode::OK, body.as_bytes()).unwrap_err();
                assert_eq!(
                    err.downcast_ref::<LoginError>().unwrap().code,
                    "AUTH_INVALID_RESPONSE"
                );
            }
            for body in [
                r#"{"success":false,"token":"t","sessionId":"s"}"#,
                r#"{"errMsg":"denied","token":"t","sessionId":"s"}"#,
            ] {
                assert!(parse_response(step, StatusCode::OK, body.as_bytes()).is_err());
            }
        }
    }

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
