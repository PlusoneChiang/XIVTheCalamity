use anyhow::{Context, Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::{aead, hmac, pbkdf2};
use serde_json::{Map, Value, json};
use std::{
    num::NonZeroU32,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use xivthecalamity::config;

static STORE: Mutex<()> = Mutex::new(());

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| anyhow!("無法取得隨機資料"))?;
    Ok(bytes)
}

fn key(password: &str, salt: &[u8], legacy: bool) -> Result<aead::LessSafeKey> {
    let mut bytes = [0; 32];
    let legacy_salt;
    let salt = if legacy {
        legacy_salt = salt.iter().map(|&b| char::from(b)).collect::<String>();
        legacy_salt.as_bytes()
    } else {
        salt
    };
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(100_000).unwrap(),
        salt,
        password.as_bytes(),
        &mut bytes,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes)
        .map_err(|_| anyhow!("無法初始化帳號加密"))?;
    Ok(aead::LessSafeKey::new(key))
}

fn encrypt(password: &str, plain: &str) -> Result<String> {
    let salt = random::<16>()?;
    let iv = random::<12>()?;
    let mut out = [salt.as_slice(), iv.as_slice(), plain.as_bytes()].concat();
    let tag = key(password, &salt, false)?
        .seal_in_place_separate_tag(
            aead::Nonce::assume_unique_for_key(iv),
            aead::Aad::empty(),
            &mut out[28..],
        )
        .map_err(|_| anyhow!("帳號加密失敗"))?;
    out.extend_from_slice(tag.as_ref());
    Ok(STANDARD.encode(out))
}

fn decrypt(password: &str, blob: &str, legacy: bool) -> Result<String> {
    let mut bytes = STANDARD.decode(blob)?;
    ensure!(bytes.len() >= 44, "帳號加密資料不完整");
    let key = key(password, &bytes[..16], legacy)?;
    let iv = aead::Nonce::try_assume_unique_for_key(&bytes[16..28])
        .map_err(|_| anyhow!("帳號加密資料無效"))?;
    let plain = key
        .open_in_place(iv, aead::Aad::empty(), &mut bytes[28..])
        .map_err(|_| anyhow!("無法解密帳號資料"))?;
    Ok(std::str::from_utf8(plain)?.to_owned())
}

fn master(root: &Path, create: bool) -> Result<String> {
    let path = config::storage_path(root, "encryptionKey")?;
    match config::read(&path)? {
        Some(data) => Ok(data["encryptionKey"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("既有加密金鑰無效")?
            .to_owned()),
        None => {
            ensure!(create, "找不到既有帳號加密金鑰");
            let value = random::<32>()?
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            config::write(
                &path,
                &json!({"encryptionKey":value,"createdAt":now()?.as_millis(),"version":"1.0"}),
            )?;
            Ok(value)
        }
    }
}

fn now() -> Result<std::time::Duration> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?)
}

fn records(root: &Path, kind: &str) -> Result<Map<String, Value>> {
    match config::read(&config::storage_path(root, kind)?)? {
        None => Ok(Map::new()),
        Some(Value::Object(data)) if data.values().all(Value::is_object) => Ok(data),
        _ => Err(anyhow!("既有帳號檔案格式無效")),
    }
}

// Retain legacy files for rollback and import their entries into the current format before a write.
fn accounts(root: &Path) -> Result<Map<String, Value>> {
    let mut current = records(root, "credentials")?;
    let passwords = records(root, "legacyPasswords")?;
    let otps = records(root, "legacyOtpSecrets")?;
    let mut candidates = passwords.keys().chain(otps.keys()).collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    let mut master_key = None;
    for email in candidates {
        if current.contains_key(email) {
            continue;
        }
        let decode = |record: Option<&Value>,
                      field: &str,
                      master_key: &mut Option<String>|
         -> Result<Option<String>> {
            let Some(blob) = record
                .and_then(|r| r[field].as_str())
                .filter(|s| !s.is_empty())
            else {
                return Ok(None);
            };
            if master_key.is_none() {
                *master_key = Some(master(root, false)?);
            }
            let key = master_key.as_deref().unwrap();
            Ok(Some(encrypt(key, &decrypt(key, blob, true)?)?))
        };
        let p = passwords.get(email);
        let o = otps.get(email);
        let password = decode(p, "password", &mut master_key)?;
        let otp = decode(o, "otpSecret", &mut master_key)?;
        let saved = p.or(o).and_then(|r| r["savedAt"].as_u64()).unwrap_or(0);
        let last = p
            .or(o)
            .and_then(|r| r["lastUsedAt"].as_u64())
            .unwrap_or(saved);
        current.insert(
            email.clone(),
            json!({"email":email,"password":password,"otpSecret":otp,
            "autoFillOTP":o.is_some_and(|r|r["autoFillOTP"].as_bool().unwrap_or(true)),
            "savedAt":saved,"lastUsedAt":last}),
        );
    }
    Ok(current)
}

fn write(root: &Path, accounts: Map<String, Value>) -> Result<()> {
    config::write(
        &config::storage_path(root, "credentials")?,
        &Value::Object(accounts),
    )
}

fn email(args: &Value) -> Result<&str> {
    let email = args["email"].as_str().context("缺少帳號")?;
    ensure!(email.len() <= 254 && email.contains('@'), "帳號格式無效");
    Ok(email)
}

fn totp(secret: &str, seconds: u64) -> Result<String> {
    let mut bytes = Vec::new();
    let mut bits = 0;
    let mut acc = 0u16;
    let secret: String = secret
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    for char in secret.trim_end_matches('=').bytes() {
        let value = match char.to_ascii_uppercase() {
            c @ b'A'..=b'Z' => c - b'A',
            c @ b'2'..=b'7' => c - b'2' + 26,
            _ => return Err(anyhow!("OTP 金鑰須為 Base32")),
        };
        acc = (acc << 5) | u16::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    ensure!(bytes.len() >= 10 && acc == 0, "OTP 金鑰長度或格式無效");
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &bytes);
    let digest = hmac::sign(&key, &(seconds / 30).to_be_bytes());
    let digest = digest.as_ref();
    let offset = (digest[19] & 15) as usize;
    let code = u32::from_be_bytes(digest[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    Ok(format!("{:06}", code % 1_000_000))
}

pub(super) fn dispatch(root: &Path, op: &str, args: &Value) -> Result<Value> {
    if op == "generateOtp" {
        let secret = args["otpSecret"].as_str().context("缺少 OTP 金鑰")?;
        ensure!(secret.len() <= 256, "OTP 金鑰過長");
        return Ok(json!({"otp":totp(secret,now()?.as_secs())?}));
    }
    let _lock = STORE
        .lock()
        .map_err(|_| anyhow!("帳號儲存空間暫時無法使用"))?;
    ensure!(
        matches!(
            op,
            "list" | "select" | "otp" | "delete" | "removeOtp" | "bind"
        ),
        "不支援的帳號操作"
    );
    let mut accounts = accounts(root)?;
    if op == "list" {
        let mut list = accounts.iter().filter(|(_,r)|r["password"].is_string() || r["otpSecret"].is_string())
            .map(|(email,r)| json!({"email":email,"used":r["lastUsedAt"].as_u64().or_else(||r["savedAt"].as_u64()).unwrap_or(0),"profile":r["boundProfile"]}))
            .collect::<Vec<_>>();
        list.sort_by_key(|r| std::cmp::Reverse(r["used"].as_u64()));
        return Ok(json!({"accounts":list}));
    }
    let email = email(args)?;
    let record = accounts.get_mut(email).context("找不到已儲存的帳號")?;
    match op {
        "select" | "otp" => {
            let decode = |field: &str| -> Result<Option<String>> {
                record[field]
                    .as_str()
                    .map(|blob| decrypt(&master(root, false)?, blob, false))
                    .transpose()
            };
            let otp = if op == "otp" || record["autoFillOTP"].as_bool().unwrap_or(false) {
                decode("otpSecret")?
                    .map(|secret| totp(&secret, now()?.as_secs()))
                    .transpose()?
            } else {
                None
            };
            if op == "otp" {
                return Ok(json!({"otp":otp}));
            }
            let password = decode("password")?;
            Ok(
                json!({"password":password,"otp":otp,"hasOtp":record["otpSecret"].is_string(),"profile":record["boundProfile"]}),
            )
        }
        "delete" | "removeOtp" | "bind" => {
            if op == "delete" {
                // Leave a tombstone so a preserved legacy file does not resurrect this account.
                if records(root, "legacyPasswords")?.contains_key(email)
                    || records(root, "legacyOtpSecrets")?.contains_key(email)
                {
                    *record = json!({"email":email,"password":null,"otpSecret":null});
                } else {
                    accounts.remove(email);
                }
            } else if op == "removeOtp" {
                record["otpSecret"] = Value::Null;
                record["autoFillOTP"] = json!(false);
            } else {
                let profile = args["profile"].as_str().context("缺少設定檔名稱")?;
                let profiles = config::profiles(root)?;
                ensure!(
                    profile.is_empty()
                        || profiles["profiles"].as_array().is_some_and(|list| list
                            .iter()
                            .any(|v| v["name"] == profile || v == profile)),
                    "找不到此設定檔"
                );
                record["boundProfile"] = if profile.is_empty() {
                    Value::Null
                } else {
                    json!(profile)
                };
            }
            write(root, accounts)?;
            Ok(Value::Null)
        }
        _ => unreachable!(),
    }
}

pub(super) fn after_login(root: &Path, args: &Value) -> Result<()> {
    let _lock = STORE
        .lock()
        .map_err(|_| anyhow!("帳號儲存空間暫時無法使用"))?;
    let email = email(args)?;
    let remember = args["remember"].as_bool() == Some(true);
    let autofill = args["autofill"].as_bool() == Some(true);
    let otp = args["otpSecret"].as_str().unwrap_or("").trim();
    let mut accounts = accounts(root)?;
    if !remember && otp.is_empty() && !accounts.contains_key(email) {
        return Ok(());
    }
    let existing_secrets = accounts
        .values()
        .any(|record| record["password"].is_string() || record["otpSecret"].is_string());
    let saved_at = now()?.as_millis();
    let record = accounts
        .entry(email.to_owned())
        .or_insert_with(|| json!({"email":email,"savedAt":saved_at}));
    if remember || !otp.is_empty() {
        let master = master(root, !existing_secrets)?;
        if remember {
            let password = args["password"].as_str().context("缺少密碼")?;
            record["password"] = json!(encrypt(&master, password)?);
            if !record["boundProfile"].is_string() {
                record["boundProfile"] = json!(config::active(root)?);
            }
        }
        if !otp.is_empty() {
            totp(otp, 0)?;
            record["otpSecret"] = json!(encrypt(&master, otp)?);
        }
    }
    if record["otpSecret"].is_string() {
        record["autoFillOTP"] = json!(autofill);
    }
    record["lastUsedAt"] = json!(saved_at);
    write(root, accounts)
}

#[test]
fn storage_roundtrip_and_rfc_totp() {
    let root = tempfile::tempdir().unwrap();
    let args = json!({"email":"example@example.invalid","password":"local-example","remember":true,"autofill":true,"otpSecret":"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"});
    after_login(root.path(), &args).unwrap();
    assert_eq!(
        dispatch(root.path(), "select", &args).unwrap()["password"],
        "local-example"
    );
    assert_eq!(
        totp(args["otpSecret"].as_str().unwrap(), 59).unwrap(),
        "287082"
    );
    dispatch(root.path(), "delete", &args).unwrap();
    assert_eq!(
        dispatch(root.path(), "list", &args).unwrap()["accounts"],
        json!([])
    );
}

#[test]
fn reads_web_crypto_and_legacy_fixtures() {
    let root = tempfile::tempdir().unwrap();
    let file = |kind| config::storage_path(root.path(), kind).unwrap();
    config::write(
        &file("encryptionKey"),
        &json!({"encryptionKey":"local-key"}),
    )
    .unwrap();
    let current = "iwPTBZAIAB3IYx3+GvQACwUFBQUFBQUFBQUFBarDVp5AWlznFsAIbYBXwD6i7CUzvOa/Fw3rnb+3";
    let legacy = "iwPTBZAIAB3IYx3+GvQACwUFBQUFBQUFBQUFBcdYnaSzGHTZz16tF2BdIb2e6khSgGh0fL1zc6cM";
    config::write(
        &file("credentials"),
        &json!({"current@example.invalid":{"password":current}}),
    )
    .unwrap();
    config::write(
        &file("legacyPasswords"),
        &json!({"old@example.invalid":{"password":legacy}}),
    )
    .unwrap();
    for email in ["current@example.invalid", "old@example.invalid"] {
        let args = json!({"email":email});
        assert_eq!(
            dispatch(root.path(), "select", &args).unwrap()["password"],
            "local-example"
        );
        dispatch(root.path(), "delete", &args).unwrap();
        assert!(
            dispatch(root.path(), "select", &args)
                .map_or(true, |result| result["password"].is_null())
        );
    }
    assert!(file("legacyPasswords").is_file());
}
