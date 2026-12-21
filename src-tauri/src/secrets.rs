use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::path::Path;

const KEYRING_SERVICE: &str = "AIQuotaIsland";
const CRED_CHUNK_CHARS: usize = 900;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiOAuthSecret {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub account_id: Option<String>,
    pub email: Option<String>,
    pub plan_hint: Option<String>,
    pub client_id: Option<String>,
    pub last_refresh: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleOAuthSecret {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub expiry_unix: Option<i64>,
    pub email: Option<String>,
    pub hosted_domain: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeOAuthSecret {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expiry_unix: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeySecret {
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleOAuthClientConfig {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgyProfileSecret {
    pub token_filename: String,
    pub token_json: String,
    pub installation_id: String,
    pub email: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
}

fn entry(key: &str) -> Result<Entry> {
    Entry::new(KEYRING_SERVICE, key).map_err(|e| anyhow!("Windows Credential Manager error: {e}"))
}

fn save_json<T: Serialize>(key: &str, value: &T) -> Result<()> {
    let raw = serde_json::to_string(value).context("failed to serialize secret payload")?;
    let _ = delete_key(key);

    // Windows Credential Manager enforces CRED_MAX_CREDENTIAL_BLOB_SIZE (2,560 bytes).
    // Since `keyring` stores UTF-16LE, chunk on char boundaries at 900 chars (<= 1,800 bytes for BMP).
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_chars = 0usize;
    for ch in raw.chars() {
        if cur_chars >= CRED_CHUNK_CHARS {
            chunks.push(std::mem::take(&mut cur));
            cur_chars = 0;
        }
        cur.push(ch);
        cur_chars += 1;
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }

    if chunks.len() == 1 {
        entry(key)?
            .set_password(&chunks[0])
            .map_err(|e| anyhow!("failed to store credential '{key}': {e}"))?;
        return Ok(());
    }

    for (idx, chunk) in chunks.iter().enumerate() {
        let part_key = format!("{key}#p{idx}");
        entry(&part_key)?
            .set_password(chunk)
            .map_err(|e| anyhow!("failed to store credential chunk '{part_key}': {e}"))?;
    }
    let meta = format!("__chunked__:{}:{}", chunks.len(), raw.len());
    entry(key)?
        .set_password(&meta)
        .map_err(|e| anyhow!("failed to store credential manifest '{key}': {e}"))?;
    Ok(())
}

fn load_json<T: for<'de> Deserialize<'de>>(key: &str) -> Result<Option<T>> {
    let raw = match entry(key)?.get_password() {
        Ok(r) => r,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(anyhow!("failed to read credential '{key}': {e}")),
    };

    let full = if let Some(rest) = raw.strip_prefix("__chunked__:") {
        let count_str = rest.split(':').next().unwrap_or("0");
        let count: usize = count_str
            .parse()
            .map_err(|_| anyhow!("corrupt chunk count in credential '{key}'"))?;
        let mut combined = String::new();
        for idx in 0..count {
            let part_key = format!("{key}#p{idx}");
            let part = entry(&part_key)?
                .get_password()
                .map_err(|e| anyhow!("missing credential chunk '{part_key}': {e}"))?;
            combined.push_str(&part);
        }
        combined
    } else {
        raw
    };

    let parsed = serde_json::from_str::<T>(&full)
        .map_err(|e| anyhow!("corrupt credential entry '{key}': {e}"))?;
    Ok(Some(parsed))
}

fn delete_key(key: &str) -> Result<()> {
    if let Ok(raw) = entry(key)?.get_password() {
        if let Some(rest) = raw.strip_prefix("__chunked__:") {
            if let Some(count) = rest.split(':').next().and_then(|s| s.parse::<usize>().ok()) {
                for idx in 0..count {
                    let _ = entry(&format!("{key}#p{idx}"))?.delete_credential();
                }
            }
        }
    }
    match entry(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(anyhow!("failed to delete credential '{key}': {e}")),
    }
}

pub fn openai_secret_key(account_id: &str) -> String {
    format!("openai:{account_id}:oauth")
}
pub fn google_secret_key(account_id: &str) -> String {
    format!("google:{account_id}:oauth")
}
pub fn agy_profile_secret_key(account_id: &str) -> String {
    format!("agy_profile:{account_id}:token")
}
pub fn claude_secret_key(account_id: &str) -> String {
    format!("claude:{account_id}:oauth")
}
pub fn apikey_secret_key(kind_tag: &str, account_id: &str) -> String {
    format!("{kind_tag}:{account_id}:token")
}
pub const GOOGLE_CLIENT_CONFIG_KEY: &str = "google:oauth_client_config";

pub fn save_openai_secret(account_id: &str, secret: &OpenAiOAuthSecret) -> Result<()> {
    save_json(&openai_secret_key(account_id), secret)
}
pub fn load_openai_secret(account_id: &str) -> Result<Option<OpenAiOAuthSecret>> {
    load_json(&openai_secret_key(account_id))
}
pub fn delete_openai_secret(account_id: &str) -> Result<()> {
    delete_key(&openai_secret_key(account_id))
}
pub fn has_openai_secret(account_id: &str) -> bool {
    matches!(load_openai_secret(account_id), Ok(Some(_)))
}

pub fn save_google_secret(account_id: &str, secret: &GoogleOAuthSecret) -> Result<()> {
    save_json(&google_secret_key(account_id), secret)
}
pub fn load_google_secret(account_id: &str) -> Result<Option<GoogleOAuthSecret>> {
    load_json(&google_secret_key(account_id))
}
pub fn delete_google_secret(account_id: &str) -> Result<()> {
    delete_key(&google_secret_key(account_id))
}
pub fn has_google_secret(account_id: &str) -> bool {
    matches!(load_google_secret(account_id), Ok(Some(_)))
}

pub fn save_agy_profile_secret(account_id: &str, secret: &AgyProfileSecret) -> Result<()> {
    save_json(&agy_profile_secret_key(account_id), secret)
}
pub fn load_agy_profile_secret(account_id: &str) -> Result<Option<AgyProfileSecret>> {
    load_json(&agy_profile_secret_key(account_id))
}
pub fn delete_agy_profile_secret(account_id: &str) -> Result<()> {
    delete_key(&agy_profile_secret_key(account_id))
}
pub fn has_agy_profile_secret(account_id: &str) -> bool {
    matches!(load_agy_profile_secret(account_id), Ok(Some(_)))
}

pub fn save_claude_secret(account_id: &str, secret: &ClaudeOAuthSecret) -> Result<()> {
    save_json(&claude_secret_key(account_id), secret)
}
pub fn load_claude_secret(account_id: &str) -> Result<Option<ClaudeOAuthSecret>> {
    load_json(&claude_secret_key(account_id))
}
pub fn delete_claude_secret(account_id: &str) -> Result<()> {
    delete_key(&claude_secret_key(account_id))
}
pub fn has_claude_secret(account_id: &str) -> bool {
    matches!(load_claude_secret(account_id), Ok(Some(_)))
}

pub fn save_api_key_secret(kind_tag: &str, account_id: &str, token: &str) -> Result<()> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("API Key / Token 不能为空"));
    }
    save_json(
        &apikey_secret_key(kind_tag, account_id),
        &ApiKeySecret {
            token: trimmed.to_string(),
        },
    )
}
pub fn load_api_key_secret(kind_tag: &str, account_id: &str) -> Result<Option<String>> {
    Ok(load_json::<ApiKeySecret>(&apikey_secret_key(kind_tag, account_id))?.map(|s| s.token))
}
pub fn delete_api_key_secret(kind_tag: &str, account_id: &str) -> Result<()> {
    delete_key(&apikey_secret_key(kind_tag, account_id))
}
pub fn has_api_key_secret(kind_tag: &str, account_id: &str) -> bool {
    matches!(load_api_key_secret(kind_tag, account_id), Ok(Some(_)))
}

const API_KEY_TAGS: &[&str] = &[
    "grok",
    "copilot",
    "cursor",
    "zhipu",
    "mini_max",
    "deep_seek",
    "open_router",
    "moonshot",
    "silicon_flow",
    "one_api",
    "open_ai_api",
    "anthropic_api",
    "mistral",
    "perplexity",
    "together",
    "muse",
    "manus",
    "poe",
    "xai_api",
    "eleven_labs",
    "custom",
];

pub fn has_any_account_secret(account_id: &str) -> bool {
    if has_openai_secret(account_id)
        || has_google_secret(account_id)
        || has_agy_profile_secret(account_id)
        || has_claude_secret(account_id)
    {
        return true;
    }
    API_KEY_TAGS
        .iter()
        .any(|tag| has_api_key_secret(tag, account_id))
}

pub fn delete_all_secrets_for_account(account_id: &str) {
    let _ = delete_openai_secret(account_id);
    let _ = delete_google_secret(account_id);
    let _ = delete_agy_profile_secret(account_id);
    let _ = delete_claude_secret(account_id);
    for tag in API_KEY_TAGS {
        let _ = delete_api_key_secret(tag, account_id);
    }
}

pub fn save_google_oauth_client(cfg: &GoogleOAuthClientConfig) -> Result<()> {
    save_json(GOOGLE_CLIENT_CONFIG_KEY, cfg)
}
pub fn load_google_oauth_client() -> Result<Option<GoogleOAuthClientConfig>> {
    load_json(GOOGLE_CLIENT_CONFIG_KEY)
}

#[derive(Debug, Default, Clone)]
pub struct JwtClaims {
    pub email: Option<String>,
    pub subject: Option<String>,
    pub hosted_domain: Option<String>,
    pub plan_hint: Option<String>,
    pub account_id: Option<String>,
    pub exp: Option<i64>,
}

pub fn decode_jwt_claims(token: &str) -> JwtClaims {
    let mut parts = token.split('.');
    let _header = parts.next();
    let Some(payload) = parts.next() else {
        return JwtClaims::default();
    };
    let decoded = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| URL_SAFE.decode(payload));
    let Ok(bytes) = decoded else {
        return JwtClaims::default();
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return JwtClaims::default();
    };
    let email = val
        .get("email")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let subject = val
        .get("sub")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let hosted_domain = val
        .get("hd")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let exp = val.get("exp").and_then(|v| v.as_i64());
    let auth_ns = val.get("https://api.openai.com/auth");
    let plan_hint = auth_ns
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let account_id = auth_ns
        .and_then(|a| a.get("chatgpt_account_id"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    JwtClaims {
        email,
        subject,
        hosted_domain,
        plan_hint,
        account_id,
        exp,
    }
}

pub fn parse_codex_auth_json(raw: &str) -> Result<OpenAiOAuthSecret> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Codex auth JSON: {e}"))?;
    let tokens = val
        .get("tokens")
        .ok_or_else(|| anyhow!("missing 'tokens' object in Codex auth.json"))?;
    let access_token = tokens
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("missing 'tokens.access_token' in Codex auth.json"))?
        .to_string();
    let refresh_token = tokens
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let id_token = tokens
        .get("id_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let explicit_account_id = tokens
        .get("account_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let client_id = tokens
        .get("oauth_provenance")
        .and_then(|p| p.get("client_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let claims = id_token
        .as_deref()
        .map(decode_jwt_claims)
        .unwrap_or_else(|| decode_jwt_claims(&access_token));

    Ok(OpenAiOAuthSecret {
        access_token,
        refresh_token,
        id_token,
        account_id: explicit_account_id.or(claims.account_id),
        email: claims.email,
        plan_hint: claims.plan_hint,
        client_id,
        last_refresh: Some(crate::models::now_unix()),
    })
}

pub fn default_codex_auth_path() -> Option<std::path::PathBuf> {
    if let Some(codex_home) = std::env::var_os("CODEX_HOME") {
        let p = std::path::PathBuf::from(codex_home).join("auth.json");
        if p.exists() {
            return Some(p);
        }
    }
    dirs::home_dir().map(|h| h.join(".codex").join("auth.json"))
}

pub fn read_codex_auth_file(path: &Path) -> Result<OpenAiOAuthSecret> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read Codex auth file at {}", path.display()))?;
    parse_codex_auth_json(&raw)
}

pub fn parse_google_oauth_json(raw: &str) -> Result<GoogleOAuthSecret> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Google OAuth JSON: {e}"))?;
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let id_token = val
        .get("id_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if access_token.is_none() && refresh_token.is_none() {
        return Err(anyhow!(
            "Google OAuth JSON must contain at least 'access_token' or 'refresh_token'"
        ));
    }
    let expiry_unix = val.get("expiry_date").and_then(|v| v.as_i64()).map(|ms| {
        if ms > 10_000_000_000 {
            ms / 1000
        } else {
            ms
        }
    });
    let claims = id_token
        .as_deref()
        .map(decode_jwt_claims)
        .unwrap_or_default();
    Ok(GoogleOAuthSecret {
        access_token,
        refresh_token,
        id_token,
        expiry_unix: expiry_unix.or(claims.exp),
        email: claims.email,
        hosted_domain: claims.hosted_domain,
        subject: claims.subject,
    })
}

pub fn read_google_oauth_file(path: &Path) -> Result<GoogleOAuthSecret> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read Google OAuth file at {}", path.display()))?;
    parse_google_oauth_json(&raw)
}

pub fn default_claude_credentials_path() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        let p = std::path::PathBuf::from(dir).join(".credentials.json");
        if p.exists() {
            return Some(p);
        }
    }
    dirs::home_dir().map(|h| h.join(".claude").join(".credentials.json"))
}

pub fn parse_claude_credentials_json(raw: &str) -> Result<ClaudeOAuthSecret> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Claude credentials JSON: {e}"))?;
    let oauth = val
        .get("claudeAiOauth")
        .ok_or_else(|| anyhow!("该文件缺少 claudeAiOauth 字段（请先运行 claude 并执行 /login 完成 CLI 登录）"))?;
    let access_token = oauth
        .get("accessToken")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("claudeAiOauth 缺少 accessToken"))?
        .to_string();
    let refresh_token = oauth
        .get("refreshToken")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);
    let expiry_unix = oauth.get("expiresAt").and_then(|v| v.as_i64()).map(|ms| {
        if ms > 10_000_000_000 {
            ms / 1000
        } else {
            ms
        }
    });
    Ok(ClaudeOAuthSecret {
        access_token,
        refresh_token,
        expiry_unix,
    })
}

pub fn read_claude_credentials_file(path: &Path) -> Result<ClaudeOAuthSecret> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read Claude credentials file at {}", path.display()))?;
    parse_claude_credentials_json(&raw)
}

pub fn default_grok_auth_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join(".grok").join("auth.json"))
}

pub fn read_grok_auth_token_from_file(path: &Path) -> Result<String> {
    let raw = std::fs::read_to_string(path)?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;
    val.get("access_token")
        .or_else(|| val.get("token"))
        .or_else(|| val.get("tokens").and_then(|t| t.get("access_token")))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| anyhow!("Grok auth.json 缺少 access_token"))
}

pub fn parse_google_oauth_client_json(raw: &str) -> Result<GoogleOAuthClientConfig> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("Google OAuth 客户端 JSON 无效: {e}"))?;
    let node = val
        .get("installed")
        .or_else(|| val.get("web"))
        .unwrap_or(&val);
    let client_id = node
        .get("client_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("JSON 中缺少 installed.client_id 或 client_id 字段"))?;
    let client_secret = node
        .get("client_secret")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("JSON 中缺少 installed.client_secret 或 client_secret 字段"))?;
    Ok(GoogleOAuthClientConfig {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
    })
}

pub fn read_google_oauth_client_file(path: &Path) -> Result<GoogleOAuthClientConfig> {
    let raw = std::fs::read_to_string(path).with_context(|| {
        format!(
            "failed to read Google OAuth client JSON at {}",
            path.display()
        )
    })?;
    parse_google_oauth_client_json(&raw)
}

pub fn default_muse_auth_path() -> Option<std::path::PathBuf> {
    if let Ok(explicit) = std::env::var("MUSE_AUTH_PATH") {
        let p = std::path::PathBuf::from(explicit.trim());
        if p.exists() {
            return Some(p);
        }
    }
    dirs::home_dir().map(|h| h.join(".config").join("muse").join("auth.json"))
}

pub fn parse_muse_token_json(raw: &str) -> Result<String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("Muse auth.json 无效: {e}"))?;
    val.get("providers")
        .and_then(|p| p.get("meta"))
        .and_then(|m| m.get("access_token"))
        .or_else(|| val.get("access_token"))
        .or_else(|| val.get("token"))
        .or_else(|| val.get("api_key"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| anyhow!("Muse auth.json 未包含内联 access_token（可改用 muse usage --json）"))
}

pub fn read_muse_token_from_file(path: &Path) -> Result<String> {
    let raw = std::fs::read_to_string(path)?;
    parse_muse_token_json(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_openai_jwt_claims_safely() {
        let payload = URL_SAFE_NO_PAD.encode(
            r#"{"email":"user@example.com","exp":1800000000,"https://api.openai.com/auth":{"chatgpt_plan_type":"plus","chatgpt_account_id":"acct-123"}}"#,
        );
        let token = format!("header.{payload}.sig");
        let claims = decode_jwt_claims(&token);
        assert_eq!(claims.email.as_deref(), Some("user@example.com"));
        assert_eq!(claims.plan_hint.as_deref(), Some("plus"));
        assert_eq!(claims.account_id.as_deref(), Some("acct-123"));
    }

    #[test]
    fn parses_codex_and_claude_and_google_credentials() {
        let codex = r#"{"tokens":{"access_token":"tok_a","refresh_token":"tok_r","account_id":"acct_1"}}"#;
        assert_eq!(parse_codex_auth_json(codex).unwrap().access_token, "tok_a");

        let claude = r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat-1","refreshToken":"sk-ant-ort-1","expiresAt":1800000000000}}"#;
        let cp = parse_claude_credentials_json(claude).unwrap();
        assert_eq!(cp.access_token, "sk-ant-oat-1");
        assert_eq!(cp.expiry_unix, Some(1800000000));

        let google = r#"{"access_token":"g_a","refresh_token":"g_r","expiry_date":1790000000000}"#;
        assert_eq!(parse_google_oauth_json(google).unwrap().expiry_unix, Some(1790000000));

        let desktop_client = r#"{"installed":{"client_id":"123.apps.googleusercontent.com","client_secret":"GOCSPX-test"}}"#;
        let parsed_dc = parse_google_oauth_client_json(desktop_client).unwrap();
        assert_eq!(parsed_dc.client_id, "123.apps.googleusercontent.com");
        assert_eq!(parsed_dc.client_secret, "GOCSPX-test");

        let flat_client = r#"{"client_id":"456.apps.googleusercontent.com","client_secret":"GOCSPX-flat"}"#;
        assert_eq!(parse_google_oauth_client_json(flat_client).unwrap().client_id, "456.apps.googleusercontent.com");

        let muse = r#"{"providers":{"meta":{"access_token":"dca:sample_token"}}}"#;
        assert_eq!(parse_muse_token_json(muse).unwrap(), "dca:sample_token");
    }

    #[test]
    fn keyring_roundtrip_temp_and_large_payload() {
        let key = format!("test:unit:{}", uuid::Uuid::new_v4());
        let val = GoogleOAuthClientConfig {
            client_id: "cid".into(),
            client_secret: "csec".into(),
        };
        save_json(&key, &val).expect("save to Windows Credential Manager");
        let loaded: Option<GoogleOAuthClientConfig> = load_json(&key).expect("load");
        delete_key(&key).expect("cleanup");
        assert_eq!(loaded.unwrap().client_id, "cid");

        let lkey = format!("test:large:{}", uuid::Uuid::new_v4());
        let lval = OpenAiOAuthSecret {
            access_token: "a".repeat(2100),
            refresh_token: Some("r".repeat(300)),
            id_token: Some("i".repeat(2100)),
            account_id: Some("acct-123".into()),
            email: Some("user@example.com".into()),
            plan_hint: Some("plus".into()),
            client_id: Some("app_test".into()),
            last_refresh: Some(1800000000),
        };
        save_json(&lkey, &lval).expect("save chunked payload");
        let lloaded: Option<OpenAiOAuthSecret> = load_json(&lkey).expect("load chunked payload");
        delete_key(&lkey).expect("cleanup chunked");
        assert_eq!(lloaded.unwrap().access_token.len(), 2100);

        let agy_acct = format!("unit-agy-{}", uuid::Uuid::new_v4());
        let agy_secret = AgyProfileSecret {
            token_filename: "antigravity-oauth-token".into(),
            token_json: serde_json::json!({
                "id_token_email": "second@example.com",
                "token": {
                    "access_token": "tok_agy_sample",
                    "refresh_token": "ref_agy_sample"
                }
            })
            .to_string(),
            installation_id: uuid::Uuid::new_v4().to_string(),
            email: Some("second@example.com".into()),
            subject: Some("sub-123".into()),
        };
        save_agy_profile_secret(&agy_acct, &agy_secret).expect("save agy profile");
        assert!(has_agy_profile_secret(&agy_acct));
        assert!(has_any_account_secret(&agy_acct));
        assert_eq!(
            load_agy_profile_secret(&agy_acct).unwrap().as_ref(),
            Some(&agy_secret)
        );
        delete_all_secrets_for_account(&agy_acct);
        assert!(!has_agy_profile_secret(&agy_acct));
        assert!(!has_any_account_secret(&agy_acct));
    }
}
