// MIT-adapted protocol logic ported from steipete/CodexBar
// (GeminiStatusProbe.swift & AntigravityQuotaSummaryParser.swift).

use crate::models::{
    now_unix, ModelQuota, QuotaProvenance, QuotaStatus, QuotaWindow, ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets::{self, GoogleOAuthClientConfig, GoogleOAuthSecret};
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const LOAD_CODE_ASSIST_URL: &str = "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist";
const RETRIEVE_USER_QUOTA_URL: &str =
    "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota";
const FETCH_AVAILABLE_MODELS_URL: &str =
    "https://cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels";
const FETCH_AVAILABLE_MODELS_SANDBOX_URL: &str =
    "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:fetchAvailableModels";
const PROJECTS_URL: &str = "https://cloudresourcemanager.googleapis.com/v1/projects";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";

#[derive(Debug, Default)]
pub struct CodeAssistStatus {
    pub project_id: Option<String>,
    pub tier_label: Option<String>,
    pub consumer_client_unsupported: bool,
}

pub fn discover_google_oauth_client() -> Option<GoogleOAuthClientConfig> {
    if let Ok(Some(cfg)) = secrets::load_google_oauth_client() {
        if !cfg.client_id.trim().is_empty() && !cfg.client_secret.trim().is_empty() {
            return Some(cfg);
        }
    }
    if let (Ok(id), Ok(secret)) = (
        std::env::var("GEMINI_OAUTH_CLIENT_ID"),
        std::env::var("GEMINI_OAUTH_CLIENT_SECRET"),
    ) {
        if !id.trim().is_empty() && !secret.trim().is_empty() {
            return Some(GoogleOAuthClientConfig {
                client_id: id,
                client_secret: secret,
            });
        }
    }
    discover_from_installed_gemini_cli()
}

fn discover_from_installed_gemini_cli() -> Option<GoogleOAuthClientConfig> {
    let mut candidates = Vec::new();
    if let Ok(explicit) = std::env::var("GEMINI_OAUTH2_JS_PATH") {
        candidates.push(std::path::PathBuf::from(explicit));
    }
    if let Some(appdata) = dirs::data_dir() {
        let base = appdata.join("npm").join("node_modules").join("@google");
        candidates.push(
            base.join("gemini-cli-core")
                .join("dist/src/code_assist/oauth2.js"),
        );
        candidates.push(
            base.join("gemini-cli")
                .join("node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js"),
        );
    }
    if let Some(local) = dirs::data_local_dir() {
        for sub in [
            "npm/node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js",
            "npm/node_modules/@google/gemini-cli/node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js",
            "pnpm/global/5/node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js",
        ] {
            candidates.push(local.join(sub));
        }
    }
    #[cfg(unix)]
    {
        for base in [
            "/opt/homebrew/lib/node_modules/@google",
            "/usr/local/lib/node_modules/@google",
        ] {
            let b = std::path::Path::new(base);
            candidates.push(b.join("gemini-cli-core/dist/src/code_assist/oauth2.js"));
            candidates.push(b.join("gemini-cli/node_modules/@google/gemini-cli-core/dist/src/code_assist/oauth2.js"));
        }
    }
    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Some(cfg) = extract_oauth_client_from_js(&content) {
                return Some(cfg);
            }
        }
    }
    None
}

fn extract_oauth_client_from_js(content: &str) -> Option<GoogleOAuthClientConfig> {
    // Look for OAUTH_CLIENT_ID = '...' and OAUTH_CLIENT_SECRET = '...' patterns without regex crate.
    let extract_after = |key: &str| -> Option<String> {
        let pos = content.find(key)?;
        let tail = &content[pos + key.len()..];
        let quote_pos = tail.find(['\'', '"'])?;
        let quote_char = tail.as_bytes()[quote_pos] as char;
        let rest = &tail[quote_pos + 1..];
        let end = rest.find(quote_char)?;
        let val = rest[..end].trim();
        if val.is_empty() {
            None
        } else {
            Some(val.to_string())
        }
    };
    let client_id = extract_after("OAUTH_CLIENT_ID")?;
    let client_secret = extract_after("OAUTH_CLIENT_SECRET")?;
    if client_id.contains(".apps.googleusercontent.com") {
        Some(GoogleOAuthClientConfig {
            client_id,
            client_secret,
        })
    } else {
        None
    }
}

pub async fn ensure_fresh_google_token(
    client: &reqwest::Client,
    account_id: &str,
    secret: &GoogleOAuthSecret,
) -> Result<GoogleOAuthSecret> {
    let now = now_unix();
    let expired = secret
        .expiry_unix
        .map(|exp| exp <= now + 60)
        .unwrap_or(secret.access_token.is_none());

    if !expired && secret.access_token.is_some() {
        return Ok(secret.clone());
    }

    let refresh_token = secret
        .refresh_token
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Google Access Token 已过期且无 refresh_token，请重新授权"))?;

    let oauth_cfg = discover_google_oauth_client().ok_or_else(|| {
        anyhow!("未配置 Google OAuth Client ID / Secret（可在设置中填写，或安装 @google/gemini-cli）")
    })?;

    let resp = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", oauth_cfg.client_id.as_str()),
            ("client_secret", oauth_cfg.client_secret.as_str()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "Google OAuth Token 刷新失败 (HTTP {})，请重新授权该账号",
            resp.status().as_u16()
        ));
    }

    let body: serde_json::Value = resp.json().await?;
    let access_token = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Google 刷新响应缺少 access_token"))?
        .to_string();
    let expires_in = body
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let id_token = body
        .get("id_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| secret.id_token.clone());

    let claims = id_token
        .as_deref()
        .map(secrets::decode_jwt_claims)
        .unwrap_or_default();

    let updated = GoogleOAuthSecret {
        access_token: Some(access_token),
        refresh_token: secret.refresh_token.clone(),
        id_token,
        expiry_unix: Some(now + expires_in),
        email: claims.email.or_else(|| secret.email.clone()),
        hosted_domain: claims.hosted_domain.or_else(|| secret.hosted_domain.clone()),
        subject: claims.subject.or_else(|| secret.subject.clone()),
    };

    let _ = secrets::save_google_secret(account_id, &updated);
    Ok(updated)
}

async fn load_code_assist(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<CodeAssistStatus> {
    let body = serde_json::json!({
        "metadata": {
            "ideType": "IDE_UNSPECIFIED",
            "platform": "PLATFORM_UNSPECIFIED",
            "pluginType": "GEMINI"
        }
    });
    let resp = client
        .post(LOAD_CODE_ASSIST_URL)
        .bearer_auth(access_token)
        .json(&body)
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(anyhow!("loadCodeAssist HTTP {}", resp.status().as_u16()));
    }

    let val: serde_json::Value = resp.json().await?;
    Ok(parse_load_code_assist(&val))
}

pub fn parse_load_code_assist(val: &serde_json::Value) -> CodeAssistStatus {
    let project_id = val
        .get("cloudaicompanionProject")
        .and_then(|p| match p {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Object(map) => {
                map.get("id").and_then(|v| v.as_str()).map(ToString::to_string)
            }
            _ => None,
        });
    let paid_name = val
        .get("paidTier")
        .and_then(|t| t.get("name"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let current_tier_id = val
        .get("currentTier")
        .and_then(|t| t.get("id"))
        .and_then(|v| v.as_str());
    let tier_label = paid_name.or_else(|| {
        current_tier_id.map(|id| match id {
            "free-tier" => "Free".into(),
            "standard-tier" => "Standard".into(),
            "legacy-tier" => "Legacy".into(),
            other => other.into(),
        })
    });
    let consumer_client_unsupported = val
        .get("ineligibleTiers")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().any(|t| {
                t.get("tierId").and_then(|v| v.as_str()) == Some("free-tier")
                    || t.get("reasonCode").and_then(|v| v.as_str()) == Some("UNSUPPORTED_CLIENT")
            })
        })
        .unwrap_or(false)
        && current_tier_id.is_none();

    CodeAssistStatus {
        project_id,
        tier_label,
        consumer_client_unsupported,
    }
}

async fn discover_project_id(client: &reqwest::Client, access_token: &str) -> Option<String> {
    let resp = client.get(PROJECTS_URL).bearer_auth(access_token).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let projects = val.get("projects")?.as_array()?;
    for p in projects {
        if let Some(pid) = p.get("projectId").and_then(|v| v.as_str()) {
            if pid.starts_with("gen-lang-client") {
                return Some(pid.to_string());
            }
        }
    }
    projects
        .first()
        .and_then(|p| p.get("projectId"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
}

#[derive(Debug, Deserialize)]
struct QuotaBucket {
    #[serde(alias = "modelId", alias = "model_id")]
    model_id: Option<String>,
    #[serde(alias = "remainingFraction", alias = "remaining_fraction")]
    remaining_fraction: Option<f64>,
    #[serde(alias = "resetTime", alias = "reset_time")]
    reset_time: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RetrieveQuotaResponse {
    buckets: Option<Vec<QuotaBucket>>,
}

/// Parses `retrieveUserQuota` JSON into a `ServiceQuota` for Gemini CLI.
pub fn parse_retrieve_user_quota(raw: &str, now: i64) -> Result<ServiceQuota> {
    let resp: RetrieveQuotaResponse =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Gemini CLI quota JSON: {e}"))?;
    let buckets = resp
        .buckets
        .ok_or_else(|| anyhow!("Gemini CLI 响应缺少 buckets"))?;

    let mut per_model: BTreeMap<String, (f64, Option<i64>)> = BTreeMap::new();
    for b in buckets {
        let Some(model_id) = b.model_id.filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(frac) = b.remaining_fraction else {
            continue;
        };
        if !frac.is_finite() {
            continue;
        }
        let frac = frac.clamp(0.0, 1.0);
        let reset = b.reset_time.as_deref().and_then(parse_rfc3339_to_unix);
        per_model
            .entry(model_id)
            .and_modify(|existing| {
                if frac < existing.0 {
                    *existing = (frac, reset);
                }
            })
            .or_insert((frac, reset));
    }

    if per_model.is_empty() {
        return Err(anyhow!("Gemini CLI 额度响应未包含有效模型桶"));
    }

    let mut models = Vec::new();
    let mut lowest_pro: Option<(f64, Option<i64>)> = None;
    let mut lowest_flash: Option<(f64, Option<i64>)> = None;

    for (model_id, (frac, reset)) in per_model {
        let pct = ((frac * 100.0) * 10.0).round() / 10.0;
        let low = model_id.to_ascii_lowercase();
        let family = if low.contains("pro") {
            if lowest_pro.map(|x| frac < x.0).unwrap_or(true) {
                lowest_pro = Some((frac, reset));
            }
            "gemini-pro"
        } else if low.contains("flash") {
            if lowest_flash.map(|x| frac < x.0).unwrap_or(true) {
                lowest_flash = Some((frac, reset));
            }
            "gemini-flash"
        } else {
            "gemini-other"
        };
        models.push(ModelQuota {
            display_name: humanize_model_id(&model_id),
            model_id,
            family: family.into(),
            remaining_percent: pct,
            resets_at: reset,
        });
    }

    let mut windows = Vec::new();
    if let Some((frac, reset)) = lowest_pro {
        let rem = ((frac * 100.0) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "gemini_cli_pro".into(),
            label: "Pro 模型池".into(),
            remaining_percent: rem,
            used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
            window_seconds: Some(86_400),
            resets_at: reset,
            is_shared: false,
        });
    }
    if let Some((frac, reset)) = lowest_flash {
        let rem = ((frac * 100.0) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "gemini_cli_flash".into(),
            label: "Flash 模型池".into(),
            remaining_percent: rem,
            used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
            window_seconds: Some(86_400),
            resets_at: reset,
            is_shared: false,
        });
    }

    Ok(ServiceQuota {
        service_id: "gemini_cli".into(),
        display_name: "Gemini CLI".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models,
        credits: None,
        shared_note: None,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

/// Parses `fetchAvailableModels` response from Google Cloud Code Assist / Antigravity.
pub fn parse_fetch_available_models(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid fetchAvailableModels JSON: {e}"))?;
    let models_obj = val
        .get("models")
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow!("Antigravity 模型响应缺少 models 对象"))?;

    let mut models = Vec::new();
    let mut lowest_gemini: Option<(f64, Option<i64>)> = None;
    let mut lowest_third_party: Option<(f64, Option<i64>)> = None;

    for (model_id, info) in models_obj {
        let qi = info
            .get("quotaInfo")
            .or_else(|| info.get("quota_info"));
        let Some(qi) = qi else {
            continue;
        };
        let frac = qi
            .get("remainingFraction")
            .or_else(|| qi.get("remaining_fraction"))
            .and_then(|v| v.as_f64());
        let Some(frac) = frac.filter(|f| f.is_finite()) else {
            continue;
        };
        let frac = frac.clamp(0.0, 1.0);
        let reset = qi
            .get("resetTime")
            .or_else(|| qi.get("reset_time"))
            .and_then(|v| v.as_str())
            .and_then(parse_rfc3339_to_unix);
        let display_name = info
            .get("displayName")
            .or_else(|| info.get("display_name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| humanize_model_id(model_id));

        let low = model_id.to_ascii_lowercase();
        let family = if low.contains("claude") || low.contains("gpt") || low.contains("o3") || low.contains("oss") {
            if lowest_third_party.map(|x| frac < x.0).unwrap_or(true) {
                lowest_third_party = Some((frac, reset));
            }
            "claude_gpt"
        } else {
            if lowest_gemini.map(|x| frac < x.0).unwrap_or(true) {
                lowest_gemini = Some((frac, reset));
            }
            "gemini"
        };

        models.push(ModelQuota {
            model_id: model_id.clone(),
            display_name,
            family: family.into(),
            remaining_percent: ((frac * 100.0) * 10.0).round() / 10.0,
            resets_at: reset,
        });
    }

    if models.is_empty() {
        return Err(anyhow!("Antigravity 模型响应未返回任何带 quotaInfo 的模型"));
    }

    let mut windows = Vec::new();
    if let Some((frac, reset)) = lowest_gemini {
        let rem = ((frac * 100.0) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "antigravity_gemini_pool".into(),
            label: "Gemini 模型池".into(),
            remaining_percent: rem,
            used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
            window_seconds: None,
            resets_at: reset,
            is_shared: false,
        });
    }
    if let Some((frac, reset)) = lowest_third_party {
        let rem = ((frac * 100.0) * 10.0).round() / 10.0;
        windows.push(QuotaWindow {
            id: "antigravity_3p_pool".into(),
            label: "Claude / GPT 池".into(),
            remaining_percent: rem,
            used_percent: ((100.0 - rem) * 10.0).round() / 10.0,
            window_seconds: None,
            resets_at: reset,
            is_shared: false,
        });
    }

    Ok(ServiceQuota {
        service_id: "antigravity".into(),
        display_name: "Antigravity".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models,
        credits: None,
        shared_note: None,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub async fn fetch_google_cloudcode_services(
    client: &reqwest::Client,
    account_id: &str,
    use_sandbox_fallback: bool,
) -> (ServiceQuota, ServiceQuota, Option<String>, Option<String>) {
    let now = now_unix();
    let raw_secret = match secrets::load_google_secret(account_id) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return (
                ServiceQuota::auth_required(
                    "antigravity",
                    "Antigravity",
                    "未授权：请在设置中完成 Google OAuth 登录或导入 OAuth JSON",
                    now,
                ),
                ServiceQuota::auth_required(
                    "gemini_cli",
                    "Gemini CLI",
                    "未授权：请在设置中完成 Google OAuth 登录或导入 oauth_creds.json",
                    now,
                ),
                None,
                None,
            );
        }
        Err(e) => {
            let msg = format!("读取 Google 凭据失败: {e}");
            return (
                ServiceQuota::error("antigravity", "Antigravity", msg.clone(), now),
                ServiceQuota::error("gemini_cli", "Gemini CLI", msg, now),
                None,
                None,
            );
        }
    };

    let secret = match ensure_fresh_google_token(client, account_id, &raw_secret).await {
        Ok(s) => s,
        Err(e) => {
            let msg = e.to_string();
            return (
                ServiceQuota::error("antigravity", "Antigravity", msg.clone(), now),
                ServiceQuota::error("gemini_cli", "Gemini CLI", msg, now),
                raw_secret.email,
                None,
            );
        }
    };

    let Some(access_token) = secret.access_token.as_deref() else {
        return (
            ServiceQuota::auth_required("antigravity", "Antigravity", "缺少 access_token", now),
            ServiceQuota::auth_required("gemini_cli", "Gemini CLI", "缺少 access_token", now),
            secret.email,
            None,
        );
    };

    let ca = load_code_assist(client, access_token).await.unwrap_or_default();
    let mut project_id = ca.project_id.clone();
    if project_id.is_none() {
        project_id = discover_project_id(client, access_token).await;
    }
    let body_json = match project_id.as_deref() {
        Some(pid) => serde_json::json!({ "project": pid }),
        None => serde_json::json!({}),
    };

    // 1. Gemini CLI (`retrieveUserQuota`)
    let gemini_cli = match client
        .post(RETRIEVE_USER_QUOTA_URL)
        .bearer_auth(access_token)
        .json(&body_json)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(txt) => parse_retrieve_user_quota(&txt, now).unwrap_or_else(|e| {
                ServiceQuota::error("gemini_cli", "Gemini CLI", e.to_string(), now)
            }),
            Err(e) => ServiceQuota::error("gemini_cli", "Gemini CLI", e.to_string(), now),
        },
        Ok(resp) if resp.status().as_u16() == 403 && ca.consumer_client_unsupported => {
            ServiceQuota::unavailable(
                "gemini_cli",
                "Gemini CLI",
                "暂不可获取：当前 Google 个人账号被 Cloud Code 标记为不支持第三方 CLI 客户端 (403)",
                now,
            )
        }
        Ok(resp) if resp.status().as_u16() == 401 => {
            ServiceQuota::auth_required("gemini_cli", "Gemini CLI", "Google 登录状态已失效 (401)", now)
        }
        Ok(resp) => ServiceQuota::error(
            "gemini_cli",
            "Gemini CLI",
            format!("retrieveUserQuota 返回 HTTP {}", resp.status().as_u16()),
            now,
        ),
        Err(e) => ServiceQuota::error(
            "gemini_cli",
            "Gemini CLI",
            format!("网络请求失败: {e}"),
            now,
        ),
    };

    // 2. Antigravity (`fetchAvailableModels`)
    let mut agy_result = fetch_models_endpoint(client, FETCH_AVAILABLE_MODELS_URL, access_token, &body_json, now).await;
    if agy_result.status != QuotaStatus::Live && use_sandbox_fallback {
        let fb = fetch_models_endpoint(
            client,
            FETCH_AVAILABLE_MODELS_SANDBOX_URL,
            access_token,
            &body_json,
            now,
        )
        .await;
        if fb.status == QuotaStatus::Live {
            agy_result = fb;
        }
    }

    (agy_result, gemini_cli, secret.email, ca.tier_label)
}

async fn fetch_models_endpoint(
    client: &reqwest::Client,
    url: &str,
    access_token: &str,
    body_json: &serde_json::Value,
    now: i64,
) -> ServiceQuota {
    match client
        .post(url)
        .bearer_auth(access_token)
        .json(body_json)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(txt) => parse_fetch_available_models(&txt, now).unwrap_or_else(|e| {
                ServiceQuota::error("antigravity", "Antigravity", e.to_string(), now)
            }),
            Err(e) => ServiceQuota::error("antigravity", "Antigravity", e.to_string(), now),
        },
        Ok(resp) if resp.status().as_u16() == 401 => ServiceQuota::auth_required(
            "antigravity",
            "Antigravity",
            "Google 登录状态已失效 (401)",
            now,
        ),
        Ok(resp) if resp.status().as_u16() == 403 => ServiceQuota::unavailable(
            "antigravity",
            "Antigravity",
            "暂不可获取：当前账号无 Cloud Code fetchAvailableModels 权限 (403)，可在设置切换为本地 agy CLI 模式",
            now,
        ),
        Ok(resp) => ServiceQuota::error(
            "antigravity",
            "Antigravity",
            format!("fetchAvailableModels 返回 HTTP {}", resp.status().as_u16()),
            now,
        ),
        Err(e) => ServiceQuota::error(
            "antigravity",
            "Antigravity",
            format!("网络请求失败: {e}"),
            now,
        ),
    }
}

/// Interactive Google OAuth 2.0 Authorization Code + PKCE loopback flow.
/// Opens the user's default browser and waits up to 180s for `127.0.0.1:<port>/oauth2callback`.
pub async fn run_google_oauth_pkce_login_uncommitted(
    client: &reqwest::Client,
) -> Result<GoogleOAuthSecret> {
    let oauth_cfg = discover_google_oauth_client().ok_or_else(|| {
        anyhow!("请先在设置中填写 Google OAuth Client ID 与 Client Secret（Desktop App 类型）")
    })?;

    let mut verifier_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    let mut state_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = URL_SAFE_NO_PAD.encode(state_bytes);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth2callback");

    let mut auth_url = url::Url::parse(GOOGLE_AUTH_URL)?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &oauth_cfg.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email profile https://www.googleapis.com/auth/cloud-platform")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent select_account")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);

    webbrowser::open(auth_url.as_str())
        .map_err(|e| anyhow!("无法打开系统浏览器进行 Google 授权: {e}"))?;

    let (mut socket, _) = tokio::time::timeout(
        std::time::Duration::from_secs(180),
        listener.accept(),
    )
    .await
    .map_err(|_| anyhow!("Google 授权超时（180 秒内未收到回调）"))??;

    let mut buf = vec![0u8; 8192];
    let n = socket.read(&mut buf).await?;
    let req_line = String::from_utf8_lossy(&buf[..n]);
    let first_line = req_line.lines().next().unwrap_or("");
    let path_and_query = first_line.split_whitespace().nth(1).unwrap_or("/");
    let parsed_url = url::Url::parse(&format!("http://127.0.0.1:{port}{path_and_query}"))?;

    let mut code: Option<String> = None;
    let mut returned_state: Option<String> = None;
    let mut oauth_err: Option<String> = None;
    for (k, v) in parsed_url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => returned_state = Some(v.into_owned()),
            "error" => oauth_err = Some(v.into_owned()),
            _ => {}
        }
    }

    let html_ok = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body style='font-family:Segoe UI,sans-serif;background:#111318;color:#f5f5f7;display:flex;align-items:center;justify-content:center;height:100vh;margin:0'><div><h2>QuotaGlass 授权成功</h2><p>可以关闭此浏览器标签页并返回应用。</p></div></body></html>";
    let html_err = "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body style='font-family:Segoe UI,sans-serif;background:#111318;color:#f5f5f7;padding:40px'><h2>授权失败或被取消</h2><p>请返回 QuotaGlass 重试。</p></body></html>";

    if oauth_err.is_some() || returned_state.as_deref() != Some(&state) || code.is_none() {
        let _ = socket.write_all(html_err.as_bytes()).await;
        return Err(anyhow!(
            "Google OAuth 回调无效或已取消 ({})",
            oauth_err.unwrap_or_else(|| "state mismatch".into())
        ));
    }

    let _ = socket.write_all(html_ok.as_bytes()).await;
    drop(socket);

    let token_resp = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", oauth_cfg.client_id.as_str()),
            ("client_secret", oauth_cfg.client_secret.as_str()),
            ("code", code.as_deref().unwrap()),
            ("code_verifier", code_verifier.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await?;

    if !token_resp.status().is_success() {
        return Err(anyhow!(
            "交换 Google OAuth Token 失败 (HTTP {})",
            token_resp.status().as_u16()
        ));
    }

    let body: serde_json::Value = token_resp.json().await?;
    let access_token = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let refresh_token = body
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let id_token = body
        .get("id_token")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let expires_in = body
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let claims = id_token
        .as_deref()
        .map(secrets::decode_jwt_claims)
        .unwrap_or_default();

    let mut email = claims.email;
    if email.is_none() {
        if let Some(tok) = access_token.as_deref() {
            if let Ok(ui_resp) = client
                .get("https://www.googleapis.com/oauth2/v2/userinfo")
                .bearer_auth(tok)
                .send()
                .await
            {
                if ui_resp.status().is_success() {
                    if let Ok(info) = ui_resp.json::<serde_json::Value>().await {
                        email = info
                            .get("email")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| s.contains('@'))
                            .map(ToString::to_string);
                    }
                }
            }
        }
    }

    let secret = GoogleOAuthSecret {
        access_token,
        refresh_token,
        id_token,
        expiry_unix: Some(now_unix() + expires_in),
        email,
        hosted_domain: claims.hosted_domain,
        subject: claims.subject,
    };
    Ok(secret)
}

pub async fn run_google_oauth_pkce_login(
    client: &reqwest::Client,
    account_id: &str,
) -> Result<GoogleOAuthSecret> {
    let secret = run_google_oauth_pkce_login_uncommitted(client).await?;
    secrets::save_google_secret(account_id, &secret)?;
    Ok(secret)
}

pub fn humanize_model_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "gpt" => "GPT".to_string(),
            "oss" => "OSS".to_string(),
            "pro" => "Pro".to_string(),
            "flash" => "Flash".to_string(),
            "gemini" => "Gemini".to_string(),
            "claude" => "Claude".to_string(),
            other => {
                let mut c = other.chars();
                match c.next() {
                    Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_retrieve_user_quota_buckets() {
        let raw = r#"{
            "buckets": [
                { "modelId": "gemini-2.5-pro", "remainingFraction": 0.65, "resetTime": "2026-12-21T08:00:00Z" },
                { "modelId": "gemini-2.5-pro", "remainingFraction": 0.50, "resetTime": "2026-12-21T08:00:00Z" },
                { "modelId": "gemini-2.5-flash", "remainingFraction": 0.92, "resetTime": "2026-12-21T08:00:00Z" }
            ]
        }"#;
        let sq = parse_retrieve_user_quota(raw, 1000).unwrap();
        assert_eq!(sq.windows.len(), 2);
        // Picks lowest fraction per model (0.50 for Pro)
        assert!((sq.windows[0].remaining_percent - 50.0).abs() < 0.1);
        assert!((sq.windows[1].remaining_percent - 92.0).abs() < 0.1);
        assert_eq!(sq.models.len(), 2);
    }

    #[test]
    fn parses_fetch_available_models_separating_families() {
        let raw = r#"{
            "models": {
                "gemini-2.5-pro": { "displayName": "Gemini 2.5 Pro", "quotaInfo": { "remainingFraction": 0.72, "resetTime": "2026-12-21T10:00:00Z" } },
                "claude-sonnet-4": { "displayName": "Claude Sonnet 4", "quotaInfo": { "remainingFraction": 0.30, "resetTime": "2026-12-21T05:00:00Z" } },
                "no-quota-model": { "displayName": "Ignored" }
            }
        }"#;
        let sq = parse_fetch_available_models(raw, 1000).unwrap();
        assert_eq!(sq.models.len(), 2);
        assert_eq!(sq.windows.len(), 2);
        assert!((sq.windows[0].remaining_percent - 72.0).abs() < 0.1);
        assert!((sq.windows[1].remaining_percent - 30.0).abs() < 0.1);
    }

    #[test]
    fn extracts_oauth_client_from_js_snippet() {
        let js = r#"const OAUTH_CLIENT_ID = '123456.apps.googleusercontent.com'; const OAUTH_CLIENT_SECRET = 'sec_abc';"#;
        let cfg = extract_oauth_client_from_js(js).unwrap();
        assert_eq!(cfg.client_id, "123456.apps.googleusercontent.com");
        assert_eq!(cfg.client_secret, "sec_abc");
    }
}
