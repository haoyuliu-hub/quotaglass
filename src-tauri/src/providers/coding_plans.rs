// Quota adapters for coding plan subscriptions:
// Cursor (personal usage-summary / team spend), Zhipu GLM / Z.ai, MiniMax Coding Plan, and Kimi Code.

use crate::models::{
    now_unix, AccountConfig, AccountKind, CreditsInfo, QuotaProvenance, QuotaStatus, QuotaWindow,
    ServiceQuota,
};
use crate::providers::parse_rfc3339_to_unix;
use crate::secrets;
use anyhow::{anyhow, Result};

fn value_as_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s
            .trim()
            .trim_end_matches('%')
            .trim_start_matches('$')
            .replace(',', "")
            .trim()
            .parse::<f64>()
            .ok(),
        _ => None,
    }
}

fn normalize_unix_ts(raw: i64) -> i64 {
    if raw > 10_000_000_000 {
        raw / 1000
    } else {
        raw
    }
}

fn parse_reset_ts(v: Option<&serde_json::Value>) -> Option<i64> {
    match v? {
        serde_json::Value::Number(n) => n.as_i64().map(normalize_unix_ts),
        serde_json::Value::String(s) => parse_rfc3339_to_unix(s)
            .or_else(|| s.trim().parse::<i64>().ok().map(normalize_unix_ts)),
        _ => None,
    }
}

fn parse_optional_budget(raw: Option<&str>) -> Option<f64> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            s.trim_start_matches('$')
                .replace(',', "")
                .trim()
                .parse::<f64>()
                .ok()
        })
        .filter(|v| *v > 0.0 && v.is_finite())
}

fn round_1(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

fn make_window(
    id: impl Into<String>,
    label: impl Into<String>,
    used_percent: f64,
    window_seconds: Option<u64>,
    resets_at: Option<i64>,
    is_shared: bool,
) -> QuotaWindow {
    let used = round_1(used_percent.clamp(0.0, 100.0));
    let rem = round_1((100.0 - used).clamp(0.0, 100.0));
    QuotaWindow {
        id: id.into(),
        label: label.into(),
        remaining_percent: rem,
        used_percent: used,
        window_seconds,
        resets_at,
        is_shared,
    }
}

pub fn parse_cursor_usage_summary(
    raw: &str,
    now: i64,
) -> Result<(ServiceQuota, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Cursor JSON: {e}"))?;
    let resets_at = parse_reset_ts(val.get("billingCycleEnd"));
    let plan_name = val
        .get("membershipType")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("Cursor {}", s.trim()));

    let plan = val
        .get("individualUsage")
        .and_then(|v| v.get("plan"))
        .ok_or_else(|| anyhow!("Cursor 响应缺少 individualUsage.plan"))?;

    let used = plan.get("used").and_then(value_as_f64);
    let limit = plan.get("limit").and_then(value_as_f64).filter(|l| *l > 0.0);
    let remaining = plan.get("remaining").and_then(value_as_f64);

    let total_used_pct = plan
        .get("totalPercentUsed")
        .and_then(value_as_f64)
        .or_else(|| match (used, limit) {
            (Some(u), Some(l)) => Some((u / l) * 100.0),
            _ => None,
        })
        .ok_or_else(|| anyhow!("Cursor 响应缺少用量百分比或上限"))?;

    let mut windows = vec![make_window(
        "cursor_plan",
        "套餐额度",
        total_used_pct,
        Some(30 * 86_400),
        resets_at,
        false,
    )];

    if let Some(auto_pct) = plan.get("autoPercentUsed").and_then(value_as_f64) {
        if auto_pct > 0.0 {
            windows.push(make_window(
                "cursor_auto",
                "Auto 用量",
                auto_pct,
                Some(30 * 86_400),
                resets_at,
                false,
            ));
        }
    }
    if let Some(api_pct) = plan.get("apiPercentUsed").and_then(value_as_f64) {
        if api_pct > 0.0 {
            windows.push(make_window(
                "cursor_api",
                "API 模型用量",
                api_pct,
                Some(30 * 86_400),
                resets_at,
                false,
            ));
        }
    }

    let on_demand = val.get("individualUsage").and_then(|v| v.get("onDemand"));
    let od_enabled = on_demand
        .and_then(|o| o.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let od_used = on_demand.and_then(|o| o.get("used")).and_then(value_as_f64);

    let credits = match (remaining, used, limit) {
        (Some(rem), _, Some(lim)) => Some(CreditsInfo {
            has_credits: rem > 0.0,
            unlimited: false,
            balance: Some(format!("{rem:.0}")),
            reset_credits_available: None,
            balance_display: Some(format!("{rem:.0} / {lim:.0}")),
            balance_amount: Some(rem),
            currency: None,
            budget_limit: Some(lim),
        }),
        (_, Some(u), Some(lim)) => {
            let rem = (lim - u).max(0.0);
            Some(CreditsInfo {
                has_credits: rem > 0.0,
                unlimited: false,
                balance: Some(format!("{rem:.0}")),
                reset_credits_available: None,
                balance_display: Some(format!("{rem:.0} / {lim:.0}")),
                balance_amount: Some(rem),
                currency: None,
                budget_limit: Some(lim),
            })
        }
        _ => None,
    };

    let shared_note = if od_enabled {
        match od_used {
            Some(u) if u > 0.0 => Some(format!("已开启 On-Demand 按量超出计费（已用 {:.0} 美分）。", u)),
            _ => Some("已开启 On-Demand 按量超出计费。".into()),
        }
    } else {
        None
    };

    Ok((
        ServiceQuota {
            service_id: "cursor_usage".into(),
            display_name: "Cursor 订阅额度".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits,
            shared_note,
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        plan_name,
    ))
}

pub fn parse_cursor_team_spend(
    raw: &str,
    budget_usd: Option<f64>,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Cursor Team JSON: {e}"))?;
    let cents = val
        .get("overallSpendCents")
        .or_else(|| val.get("spendCents"))
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("Cursor Team 响应缺少 overallSpendCents / spendCents"))?;
    let spent = (cents / 100.0).max(0.0);

    let (windows, balance_display, balance_amount, shared_note) = match budget_usd {
        Some(budget) if budget > 0.0 => {
            let rem = (budget - spent).max(0.0);
            let used_pct = (spent / budget) * 100.0;
            (
                vec![make_window(
                    "cursor_team_budget",
                    "团队本月预算剩余",
                    used_pct,
                    Some(30 * 86_400),
                    None,
                    true,
                )],
                format!("${rem:.2} / ${budget:.2}"),
                rem,
                Some(format!("团队本月已用 ${spent:.2}（基于自定义预算上限 ${budget:.2}）。")),
            )
        }
        _ => (
            Vec::new(),
            format!("已用 ${spent:.2}"),
            spent,
            Some("官方团队 Admin API 返回累计消费；填写月预算 USD 可开启百分比进度条。".into()),
        ),
    };

    Ok(ServiceQuota {
        service_id: "cursor_team".into(),
        display_name: "Cursor Team 账单".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: balance_amount > 0.0,
            unlimited: false,
            balance: Some(format!("{balance_amount:.2}")),
            reset_credits_available: None,
            balance_display: Some(balance_display),
            balance_amount: Some(balance_amount),
            currency: Some("USD".into()),
            budget_limit: budget_usd,
        }),
        shared_note,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_zhipu_quota_limit(
    raw: &str,
    now: i64,
) -> Result<(ServiceQuota, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Zhipu JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let level = data
        .get("level")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("GLM {}", s.trim().to_ascii_uppercase()));

    let limits = data
        .get("limits")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("智谱响应缺少 data.limits"))?;

    let mut windows = Vec::new();
    for (idx, item) in limits.iter().enumerate() {
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let unit = item.get("unit").and_then(|v| v.as_u64());
        let number = item.get("number").and_then(|v| v.as_u64()).unwrap_or(1);
        let usage = item.get("usage").and_then(value_as_f64);
        let current = item.get("currentValue").and_then(value_as_f64);
        let used_pct = item
            .get("percentage")
            .and_then(value_as_f64)
            .or_else(|| match (current, usage) {
                (Some(c), Some(u)) if u > 0.0 => Some((c / u) * 100.0),
                _ => None,
            });
        let Some(used_pct) = used_pct else {
            continue;
        };

        let (label, win_secs) = match (kind, unit) {
            ("TOKENS_LIMIT", Some(3)) => (
                format!("{number} 小时 Token 窗口"),
                Some(number * 3_600),
            ),
            ("TOKENS_LIMIT", Some(6)) => ("周度 Token 窗口".into(), Some(7 * 86_400)),
            ("TOKENS_LIMIT", Some(5)) => ("月度 Token 窗口".into(), Some(30 * 86_400)),
            ("TOKENS_LIMIT", _) => ("Token 额度窗口".into(), None),
            ("TIME_LIMIT", _) => ("MCP / 工具调用额度".into(), Some(30 * 86_400)),
            ("CREDIT_LIMIT", _) => ("Credits 额度".into(), None),
            _ => (format!("配额窗口 #{}", idx + 1), None),
        };

        let resets_at = parse_reset_ts(item.get("nextResetTime"));
        windows.push(make_window(
            format!("zhipu_{kind}_{}_{idx}", unit.unwrap_or(0)),
            label,
            used_pct,
            win_secs,
            resets_at,
            false,
        ));
    }

    if windows.is_empty() {
        return Err(anyhow!("智谱响应中未包含可解析的配额窗口"));
    }

    Ok((
        ServiceQuota {
            service_id: "zhipu_coding".into(),
            display_name: "智谱 GLM Coding Plan".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits: None,
            shared_note: None,
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        level,
    ))
}

pub fn parse_minimax_coding_remains(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid MiniMax JSON: {e}"))?;
    let items = val
        .get("model_remains")
        .or_else(|| val.get("data").and_then(|d| d.get("model_remains")))
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("MiniMax 响应缺少 model_remains"))?;

    let mut windows = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let model_name = item
            .get("model_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("general");
        let scope = if model_name.eq_ignore_ascii_case("general") {
            String::new()
        } else {
            format!(" · {model_name}")
        };

        // Interval (typically 5-hour window)
        let interval_status = item
            .get("current_interval_status")
            .and_then(|v| v.as_i64())
            .unwrap_or(1);
        if interval_status != 3 {
            let interval_used = item
                .get("current_interval_used_percent")
                .and_then(value_as_f64)
                .or_else(|| {
                    let total = item
                        .get("current_interval_total_count")
                        .and_then(value_as_f64)?;
                    if total <= 0.0 {
                        return None;
                    }
                    if let Some(used) = item
                        .get("current_interval_usage_count")
                        .and_then(value_as_f64)
                    {
                        return Some((used / total) * 100.0);
                    }
                    let rem = item
                        .get("current_interval_remaining_count")
                        .and_then(value_as_f64)?;
                    Some(((total - rem) / total) * 100.0)
                });
            if let Some(used_pct) = interval_used {
                windows.push(make_window(
                    format!("minimax_5h_{idx}"),
                    format!("5 小时窗口{scope}"),
                    used_pct,
                    Some(5 * 3_600),
                    parse_reset_ts(item.get("end_time")),
                    false,
                ));
            }
        }

        // Weekly window
        let weekly_status = item
            .get("current_weekly_status")
            .and_then(|v| v.as_i64())
            .unwrap_or(1);
        if weekly_status != 3 {
            let weekly_used = item
                .get("current_weekly_used_percent")
                .and_then(value_as_f64)
                .or_else(|| {
                    let total = item
                        .get("current_weekly_total_count")
                        .and_then(value_as_f64)?;
                    if total <= 0.0 {
                        return None;
                    }
                    if let Some(used) = item
                        .get("current_weekly_usage_count")
                        .and_then(value_as_f64)
                    {
                        return Some((used / total) * 100.0);
                    }
                    let rem = item
                        .get("current_weekly_remaining_count")
                        .and_then(value_as_f64)?;
                    Some(((total - rem) / total) * 100.0)
                });
            if let Some(used_pct) = weekly_used {
                windows.push(make_window(
                    format!("minimax_7d_{idx}"),
                    format!("周度窗口{scope}"),
                    used_pct,
                    Some(7 * 86_400),
                    parse_reset_ts(item.get("weekly_end_time")),
                    false,
                ));
            }
        }
    }

    if windows.is_empty() {
        return Err(anyhow!("MiniMax 响应中未包含有限的额度窗口"));
    }

    Ok(ServiceQuota {
        service_id: "minimax_coding".into(),
        display_name: "MiniMax Coding Plan".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: None,
        shared_note: None,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_kimi_code_usages(
    raw: &str,
    now: i64,
) -> Result<(ServiceQuota, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Kimi Code JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let plan = data
        .get("plan_type")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);

    let mut windows = Vec::new();
    let mut credits = None;

    for (key, label, secs) in [
        ("window_5min", "5 分钟限速窗口", 300u64),
        ("window_5h", "5 小时窗口", 5 * 3_600u64),
    ] {
        if let Some(w) = data.get(key) {
            let allowed = w.get("allowed_tokens").and_then(value_as_f64);
            let used = w.get("used_tokens").and_then(value_as_f64);
            if let (Some(a), Some(u)) = (allowed, used) {
                if a > 0.0 {
                    windows.push(make_window(
                        format!("kimi_{key}"),
                        label,
                        (u / a) * 100.0,
                        Some(secs),
                        parse_reset_ts(w.get("reset_at")),
                        false,
                    ));
                }
            }
        }
    }

    if let Some(wq) = data.get("weekly_quota") {
        let total = wq.get("total_credits").and_then(value_as_f64);
        let rem = wq.get("remaining_credits").and_then(value_as_f64);
        if let (Some(t), Some(r)) = (total, rem) {
            if t > 0.0 {
                let used_pct = ((t - r) / t) * 100.0;
                windows.push(make_window(
                    "kimi_weekly",
                    "周度额度",
                    used_pct,
                    Some(7 * 86_400),
                    parse_reset_ts(wq.get("reset_at")),
                    false,
                ));
                credits = Some(CreditsInfo {
                    has_credits: r > 0.0,
                    unlimited: false,
                    balance: Some(format!("{r:.1}")),
                    reset_credits_available: None,
                    balance_display: Some(format!("{r:.1} / {t:.1}")),
                    balance_amount: Some(r),
                    currency: None,
                    budget_limit: Some(t),
                });
            }
        }
    }

    // Fallback list shape (`usages[]` or `limits[]`)
    if windows.is_empty() {
        if let Some(arr) = data
            .get("limits")
            .or_else(|| data.get("usages"))
            .and_then(|v| v.as_array())
        {
            for (idx, item) in arr.iter().enumerate() {
                let used_pct = item
                    .get("used_percent")
                    .or_else(|| item.get("percentage"))
                    .and_then(value_as_f64)
                    .or_else(|| {
                        let rem = item.get("remaining").and_then(value_as_f64)?;
                        let lim = item.get("limit").and_then(value_as_f64)?;
                        if lim > 0.0 {
                            Some(((lim - rem) / lim) * 100.0)
                        } else {
                            None
                        }
                    });
                if let Some(up) = used_pct {
                    let lbl = item
                        .get("label")
                        .or_else(|| item.get("window"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Kimi Code 窗口");
                    windows.push(make_window(
                        format!("kimi_limit_{idx}"),
                        lbl,
                        up,
                        None,
                        parse_reset_ts(item.get("reset_at").or_else(|| item.get("resets_at"))),
                        false,
                    ));
                }
            }
        }
    }

    if windows.is_empty() {
        return Err(anyhow!("Kimi Code 响应中未包含可解析的配额窗口"));
    }

    Ok((
        ServiceQuota {
            service_id: "kimi_code".into(),
            display_name: "Kimi Code 订阅".into(),
            status: QuotaStatus::Live,
            provenance: QuotaProvenance::OfficialApi,
            status_reason: None,
            windows,
            models: Vec::new(),
            credits,
            shared_note: None,
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        plan,
    ))
}

pub async fn fetch_coding_plan_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    match account.kind {
        AccountKind::Cursor => fetch_cursor_account(client, account).await,
        AccountKind::Zhipu => fetch_zhipu_account(client, account).await,
        AccountKind::MiniMax => fetch_minimax_account(client, account).await,
        _ => (Vec::new(), None, None, false, None),
    }
}

pub async fn fetch_cursor_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let is_team = account.region.as_deref() == Some("team");
    let service_id = if is_team { "cursor_team" } else { "cursor_usage" };
    let display_name = if is_team {
        "Cursor Team 账单"
    } else {
        "Cursor 订阅额度"
    };

    let Some(token) = secrets::load_api_key_secret("cursor", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                service_id,
                display_name,
                if is_team {
                    "未配置 Cursor Team Admin API Key"
                } else {
                    "未配置 WorkosCursorSessionToken Cookie 值"
                },
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = if is_team {
        client
            .post("https://api.cursor.com/teams/spend")
            .basic_auth(token.trim(), Some(""))
            .header("Accept", "application/json")
            .json(&serde_json::json!({}))
            .send()
            .await
    } else {
        let cookie_val = if token.contains("WorkosCursorSessionToken=") {
            token.trim().to_string()
        } else {
            format!("WorkosCursorSessionToken={}", token.trim())
        };
        client
            .get("https://cursor.com/api/usage-summary")
            .header("Cookie", cookie_val)
            .header("Accept", "application/json")
            .send()
            .await
    };

    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Cursor 网络请求失败: {e}");
            return (
                vec![ServiceQuota::error(service_id, display_name, msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if !resp.status().is_success() {
        let msg = format!("{display_name} 返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error(service_id, display_name, msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    let raw = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            let msg = e.to_string();
            return (
                vec![ServiceQuota::error(service_id, display_name, msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if is_team {
        let budget = parse_optional_budget(account.custom_unit.as_deref());
        match parse_cursor_team_spend(&raw, budget, now) {
            Ok(sq) => (vec![sq], Some("Team".into()), None, true, None),
            Err(e) => {
                let msg = e.to_string();
                (
                    vec![ServiceQuota::error(service_id, display_name, msg.clone(), now)],
                    None,
                    None,
                    true,
                    Some(msg),
                )
            }
        }
    } else {
        match parse_cursor_usage_summary(&raw, now) {
            Ok((sq, plan)) => (vec![sq], plan, None, true, None),
            Err(e) => {
                let msg = e.to_string();
                (
                    vec![ServiceQuota::error(service_id, display_name, msg.clone(), now)],
                    None,
                    None,
                    true,
                    Some(msg),
                )
            }
        }
    }
}

pub async fn fetch_zhipu_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let is_global = account.region.as_deref() == Some("global");
    let url = if is_global {
        "https://api.z.ai/api/monitor/usage/quota/limit"
    } else {
        "https://open.bigmodel.cn/api/monitor/usage/quota/limit"
    };

    let Some(token) = secrets::load_api_key_secret("zhipu", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                "zhipu_coding",
                "智谱 GLM Coding Plan",
                "未配置智谱 / Z.ai API Key",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = match client
        .get(url)
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("智谱网络请求失败: {e}");
            return (
                vec![ServiceQuota::error("zhipu_coding", "智谱 GLM Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if !resp.status().is_success() {
        let msg = format!("智谱 GLM 返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error("zhipu_coding", "智谱 GLM Coding Plan", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    let raw = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            let msg = e.to_string();
            return (
                vec![ServiceQuota::error("zhipu_coding", "智谱 GLM Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    match parse_zhipu_quota_limit(&raw, now) {
        Ok((sq, plan)) => (vec![sq], plan, None, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error("zhipu_coding", "智谱 GLM Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            )
        }
    }
}

pub async fn fetch_minimax_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let is_global = account.region.as_deref() == Some("global");
    let url = if is_global {
        "https://api.minimax.io/v1/api/openplatform/coding_plan/remains"
    } else {
        "https://api.minimaxi.com/v1/api/openplatform/coding_plan/remains"
    };

    let Some(token) = secrets::load_api_key_secret("mini_max", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                "minimax_coding",
                "MiniMax Coding Plan",
                "未配置 MiniMax Coding Plan API Key",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = match client
        .get(url)
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("MiniMax 网络请求失败: {e}");
            return (
                vec![ServiceQuota::error("minimax_coding", "MiniMax Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if !resp.status().is_success() {
        let msg = format!("MiniMax 返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error("minimax_coding", "MiniMax Coding Plan", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    let raw = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            let msg = e.to_string();
            return (
                vec![ServiceQuota::error("minimax_coding", "MiniMax Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    match parse_minimax_coding_remains(&raw, now) {
        Ok(sq) => (vec![sq], None, None, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error("minimax_coding", "MiniMax Coding Plan", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            )
        }
    }
}

pub async fn fetch_kimi_code_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let Some(token) = secrets::load_api_key_secret("moonshot", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                "kimi_code",
                "Kimi Code 订阅",
                "未配置 Kimi Code API Key",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = match client
        .get("https://api.kimi.com/coding/v1/usages")
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Kimi Code 网络请求失败: {e}");
            return (
                vec![ServiceQuota::error("kimi_code", "Kimi Code 订阅", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    if !resp.status().is_success() {
        let msg = format!("Kimi Code 返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error("kimi_code", "Kimi Code 订阅", msg.clone(), now)],
            None,
            None,
            true,
            Some(msg),
        );
    }

    let raw = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            let msg = e.to_string();
            return (
                vec![ServiceQuota::error("kimi_code", "Kimi Code 订阅", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };

    match parse_kimi_code_usages(&raw, now) {
        Ok((sq, plan)) => (vec![sq], plan, None, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error("kimi_code", "Kimi Code 订阅", msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cursor_personal_and_team() {
        let personal = r#"{
            "membershipType": "pro",
            "billingCycleEnd": "2026-12-30T08:00:00.000Z",
            "individualUsage": {
                "plan": {
                    "enabled": true,
                    "used": 400,
                    "limit": 2000,
                    "remaining": 1600,
                    "totalPercentUsed": 20.0,
                    "autoPercentUsed": 12.5,
                    "apiPercentUsed": 7.5
                },
                "onDemand": { "enabled": true, "used": 0 }
            }
        }"#;
        let (sq, plan) = parse_cursor_usage_summary(personal, 1000).unwrap();
        assert_eq!(plan.as_deref(), Some("Cursor pro"));
        assert!((sq.windows[0].remaining_percent - 80.0).abs() < 0.1);
        assert_eq!(sq.windows.len(), 3);
        assert_eq!(sq.credits.unwrap().balance_display.as_deref(), Some("1600 / 2000"));

        let team = r#"{"overallSpendCents": 3450}"#;
        let tq = parse_cursor_team_spend(team, Some(100.0), 1000).unwrap();
        assert!((tq.windows[0].remaining_percent - 65.5).abs() < 0.1);
        assert_eq!(tq.credits.unwrap().balance_display.as_deref(), Some("$65.50 / $100.00"));
    }

    #[test]
    fn parses_zhipu_minimax_and_kimi_code() {
        let zhipu = r#"{
            "code": 200,
            "data": {
                "level": "pro",
                "limits": [
                    {"type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 18.5, "nextResetTime": 1797770000000},
                    {"type": "TIME_LIMIT", "unit": 5, "number": 1, "usage": 100, "currentValue": 10, "percentage": 10.0, "nextResetTime": 1797990000000}
                ]
            }
        }"#;
        let (zq, zplan) = parse_zhipu_quota_limit(zhipu, 1000).unwrap();
        assert_eq!(zplan.as_deref(), Some("GLM PRO"));
        assert!((zq.windows[0].remaining_percent - 81.5).abs() < 0.1);
        assert_eq!(zq.windows[0].resets_at, Some(1797770000));

        let minimax_pct = r#"{
            "model_remains": [{
                "model_name": "general",
                "current_interval_used_percent": "25%",
                "current_interval_status": 1,
                "end_time": 1797770000000,
                "current_weekly_used_percent": "40%",
                "current_weekly_status": 1,
                "weekly_end_time": 1798000000000
            }]
        }"#;
        let mq = parse_minimax_coding_remains(minimax_pct, 1000).unwrap();
        assert_eq!(mq.windows.len(), 2);
        assert!((mq.windows[0].remaining_percent - 75.0).abs() < 0.1);
        assert!((mq.windows[1].remaining_percent - 60.0).abs() < 0.1);

        let kimi = r#"{
            "data": {
                "plan_type": "kimi-code-pro",
                "window_5min": {"allowed_tokens": 1000, "used_tokens": 250, "reset_at": 1797770000},
                "weekly_quota": {"total_credits": 100.0, "remaining_credits": 64.5}
            }
        }"#;
        let (kq, kplan) = parse_kimi_code_usages(kimi, 1000).unwrap();
        assert_eq!(kplan.as_deref(), Some("kimi-code-pro"));
        assert!((kq.windows[0].remaining_percent - 75.0).abs() < 0.1);
        assert!((kq.windows[1].remaining_percent - 64.5).abs() < 0.1);
    }
}
