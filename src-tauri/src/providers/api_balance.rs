// MIT-adapted balance fetchers for API-key AI providers (DeepSeek, OpenRouter, Moonshot/Kimi, Custom).

use crate::models::{
    now_unix, AccountConfig, AccountKind, CreditsInfo, QuotaProvenance, QuotaStatus, QuotaWindow,
    ServiceQuota,
};
use crate::secrets;
use anyhow::{anyhow, Result};

fn currency_symbol(code: &str) -> &str {
    match code.to_ascii_uppercase().as_str() {
        "CNY" | "RMB" => "¥",
        "USD" => "$",
        "EUR" => "€",
        _ => "",
    }
}

pub fn extract_json_dot_path<'a>(root: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut cur = root;
    for seg in path.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(idx) = seg.parse::<usize>() {
            cur = cur.get(idx)?;
        } else {
            cur = cur.get(seg)?;
        }
    }
    Some(cur)
}

fn value_as_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn parse_deepseek_balance(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid DeepSeek JSON: {e}"))?;
    let infos = val
        .get("balance_infos")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("DeepSeek 响应缺少 balance_infos"))?;
    let first = infos
        .first()
        .ok_or_else(|| anyhow!("DeepSeek balance_infos 为空"))?;
    let currency = first
        .get("currency")
        .and_then(|v| v.as_str())
        .unwrap_or("CNY")
        .to_string();
    let total = first
        .get("total_balance")
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("DeepSeek total_balance 无效"))?;
    let display = format!("{}{total:.2}", currency_symbol(&currency));

    Ok(ServiceQuota {
        service_id: "deepseek_balance".into(),
        display_name: "DeepSeek API 余额".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows: Vec::new(),
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: total > 0.0,
            unlimited: false,
            balance: Some(format!("{total:.2}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(total),
            currency: Some(currency),
            budget_limit: None,
        }),
        shared_note: Some("API 按量计费账户，展示真实剩余金额（不虚构百分比）。".into()),
        fetched_at: now,
    })
}

pub fn parse_openrouter_credits(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid OpenRouter JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let total_credits = data.get("total_credits").and_then(value_as_f64);
    let total_usage = data.get("total_usage").and_then(value_as_f64);
    let (rem_amount, budget) = match (total_credits, total_usage) {
        (Some(tot), Some(used)) => ((tot - used).max(0.0), if tot > 0.0 { Some(tot) } else { None }),
        _ => {
            let limit = data.get("limit").and_then(value_as_f64);
            let limit_rem = data.get("limit_remaining").and_then(value_as_f64);
            match limit_rem {
                Some(r) => (r.max(0.0), limit.filter(|l| *l > 0.0)),
                None => return Err(anyhow!("OpenRouter 响应缺少额度字段")),
            }
        }
    };

    let display = format!("${rem_amount:.2}");
    let windows = match budget {
        Some(b) if b > 0.0 => {
            let rem_pct = (((rem_amount / b) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0;
            vec![QuotaWindow {
                id: "openrouter_credits".into(),
                label: format!("额度余额 ({display} / ${b:.2})"),
                remaining_percent: rem_pct,
                used_percent: ((100.0 - rem_pct) * 10.0).round() / 10.0,
                window_seconds: None,
                resets_at: None,
                is_shared: false,
            }]
        }
        _ => Vec::new(),
    };

    Ok(ServiceQuota {
        service_id: "openrouter_credits".into(),
        display_name: "OpenRouter Credits".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: rem_amount > 0.0,
            unlimited: false,
            balance: Some(format!("{rem_amount:.2}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(rem_amount),
            currency: Some("USD".into()),
            budget_limit: budget,
        }),
        shared_note: None,
        fetched_at: now,
    })
}

pub fn parse_moonshot_balance(raw: &str, currency: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Moonshot JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let balance = data
        .get("available_balance")
        .or_else(|| data.get("cash_balance"))
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("Moonshot 响应缺少 available_balance"))?;
    let display = format!("{}{balance:.2}", currency_symbol(currency));

    Ok(ServiceQuota {
        service_id: "moonshot_balance".into(),
        display_name: "Moonshot / Kimi 开放平台".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows: Vec::new(),
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: balance > 0.0,
            unlimited: false,
            balance: Some(format!("{balance:.2}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(balance),
            currency: Some(currency.into()),
            budget_limit: None,
        }),
        shared_note: Some("API 按量计费账户，展示真实可用余额。".into()),
        fetched_at: now,
    })
}

pub fn parse_custom_quota(
    raw: &str,
    json_path: &str,
    unit: Option<&str>,
    label: &str,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("自定义接口 JSON 解析失败: {e}"))?;
    let target = extract_json_dot_path(&val, json_path)
        .ok_or_else(|| anyhow!("JSON 中未找到路径 '{json_path}'"))?;
    let num = value_as_f64(target).ok_or_else(|| anyhow!("路径 '{json_path}' 的值不是数字"))?;
    let unit_str = unit.unwrap_or("").trim();
    let is_pct = unit_str == "%";

    let (windows, credits) = if is_pct {
        let pct = (num.clamp(0.0, 100.0) * 10.0).round() / 10.0;
        (
            vec![QuotaWindow {
                id: "custom_pct".into(),
                label: "剩余额度".into(),
                remaining_percent: pct,
                used_percent: ((100.0 - pct) * 10.0).round() / 10.0,
                window_seconds: None,
                resets_at: None,
                is_shared: false,
            }],
            None,
        )
    } else {
        let sym = currency_symbol(unit_str);
        let disp = if !sym.is_empty() {
            format!("{sym}{num:.2}")
        } else if !unit_str.is_empty() {
            format!("{num:.2} {unit_str}")
        } else {
            format!("{num:.2}")
        };
        (
            Vec::new(),
            Some(CreditsInfo {
                has_credits: num > 0.0,
                unlimited: false,
                balance: Some(format!("{num:.2}")),
                reset_credits_available: None,
                balance_display: Some(disp),
                balance_amount: Some(num),
                currency: if unit_str.is_empty() { None } else { Some(unit_str.into()) },
                budget_limit: None,
            }),
        )
    };

    Ok(ServiceQuota {
        service_id: "custom_ai".into(),
        display_name: label.to_string(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits,
        shared_note: None,
        fetched_at: now,
    })
}

pub async fn fetch_balance_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let (tag, service_id, display_name, url, currency) = match account.kind {
        AccountKind::DeepSeek => (
            "deep_seek",
            "deepseek_balance",
            "DeepSeek API 余额",
            "https://api.deepseek.com/user/balance".to_string(),
            "CNY",
        ),
        AccountKind::OpenRouter => (
            "open_router",
            "openrouter_credits",
            "OpenRouter Credits",
            "https://openrouter.ai/api/v1/credits".to_string(),
            "USD",
        ),
        AccountKind::Moonshot => {
            let is_global = account.region.as_deref() == Some("ai");
            (
                "moonshot",
                "moonshot_balance",
                "Moonshot / Kimi 开放平台",
                if is_global {
                    "https://api.moonshot.ai/v1/users/me/balance".to_string()
                } else {
                    "https://api.moonshot.cn/v1/users/me/balance".to_string()
                },
                if is_global { "USD" } else { "CNY" },
            )
        }
        AccountKind::Custom => {
            let endpoint = account
                .custom_endpoint
                .as_deref()
                .map(str::trim)
                .filter(|s| s.starts_with("https://") || s.starts_with("http://127.0.0.1"))
                .unwrap_or("");
            if endpoint.is_empty() {
                return (
                    vec![ServiceQuota::auth_required(
                        "custom_ai",
                        &account.label,
                        "请在设置中填写有效的 HTTPS 额度查询 URL 与 JSON 路径",
                        now,
                    )],
                    None,
                    None,
                    false,
                    None,
                );
            }
            ("custom", "custom_ai", account.label.as_str(), endpoint.to_string(), "")
        }
        _ => return (Vec::new(), None, None, false, None),
    };

    let Some(api_key) = secrets::load_api_key_secret(tag, &account.id).ok().flatten() else {
        return (
            vec![ServiceQuota::auth_required(
                service_id,
                display_name,
                "未配置 API Key：请在设置中安全保存至 Windows 凭据管理器",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let resp = match client
        .get(&url)
        .bearer_auth(&api_key)
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("网络请求失败: {e}");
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
            return (
                vec![ServiceQuota::error(service_id, display_name, e.to_string(), now)],
                None,
                None,
                true,
                Some(e.to_string()),
            );
        }
    };

    let parsed = match account.kind {
        AccountKind::DeepSeek => parse_deepseek_balance(&raw, now),
        AccountKind::OpenRouter => parse_openrouter_credits(&raw, now),
        AccountKind::Moonshot => parse_moonshot_balance(&raw, currency, now),
        AccountKind::Custom => parse_custom_quota(
            &raw,
            account.custom_json_path.as_deref().unwrap_or("balance"),
            account.custom_unit.as_deref(),
            &account.label,
            now,
        ),
        _ => unreachable!(),
    };

    match parsed {
        Ok(sq) => (vec![sq], None, None, true, None),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deepseek_openrouter_moonshot_and_custom() {
        let ds = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"42.50"}]}"#;
        let sq_ds = parse_deepseek_balance(ds, 1000).unwrap();
        assert_eq!(sq_ds.credits.unwrap().balance_display.as_deref(), Some("¥42.50"));

        let or = r#"{"data":{"total_credits":25.0,"total_usage":7.5}}"#;
        let sq_or = parse_openrouter_credits(or, 1000).unwrap();
        assert_eq!(sq_or.credits.unwrap().balance_display.as_deref(), Some("$17.50"));
        assert!((sq_or.windows[0].remaining_percent - 70.0).abs() < 0.1);

        let ms = r#"{"data":{"available_balance":18.8}}"#;
        let sq_ms = parse_moonshot_balance(ms, "CNY", 1000).unwrap();
        assert_eq!(sq_ms.credits.unwrap().balance_display.as_deref(), Some("¥18.80"));

        let cu = r#"{"result":{"quota":{"left":63.2}}}"#;
        let sq_cu = parse_custom_quota(cu, "result.quota.left", Some("%"), "My AI", 1000).unwrap();
        assert!((sq_cu.windows[0].remaining_percent - 63.2).abs() < 0.1);
    }
}
