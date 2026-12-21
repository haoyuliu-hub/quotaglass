// MIT-adapted balance & spend fetchers for API-key, gateway, and org-billing AI providers.

use crate::models::{
    now_unix, AccountConfig, AccountKind, CreditsInfo, QuotaProvenance, QuotaStatus, QuotaWindow,
    ServiceQuota,
};
use crate::secrets;
use anyhow::{anyhow, Result};
use chrono::Datelike;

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
        serde_json::Value::String(s) => s
            .trim()
            .trim_start_matches('$')
            .trim_start_matches('¥')
            .replace(',', "")
            .trim()
            .parse::<f64>()
            .ok(),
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

fn month_start_utc() -> chrono::DateTime<chrono::Utc> {
    let now = chrono::Utc::now();
    chrono::NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc))
        .unwrap_or(now)
}

fn normalize_gateway_base(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let valid_scheme = trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1")
        || trimmed.starts_with("http://localhost");
    if !valid_scheme {
        return None;
    }
    let base = trimmed
        .strip_suffix("/v1")
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    Some(base.to_string())
}

fn build_spend_service_quota(
    service_id: &str,
    display_name: &str,
    spent_usd: f64,
    budget_usd: Option<f64>,
    source_note: &str,
    now: i64,
) -> ServiceQuota {
    let spent = spent_usd.max(0.0);
    let (windows, balance_display, balance_amount, shared_note) = match budget_usd {
        Some(budget) if budget > 0.0 => {
            let rem = (budget - spent).max(0.0);
            let rem_pct = (((rem / budget) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0;
            (
                vec![QuotaWindow {
                    id: format!("{service_id}_budget"),
                    label: "本月预算剩余".into(),
                    remaining_percent: rem_pct,
                    used_percent: ((100.0 - rem_pct) * 10.0).round() / 10.0,
                    window_seconds: Some(30 * 86_400),
                    resets_at: None,
                    is_shared: false,
                }],
                format!("${rem:.2} / ${budget:.2}"),
                rem,
                Some(format!("{source_note} 本月已用 ${spent:.2}。")),
            )
        }
        _ => (
            Vec::new(),
            format!("已用 ${spent:.2}"),
            spent,
            Some(format!(
                "{source_note} 可在账号设置中填写月预算 USD 上限以开启百分比进度条。"
            )),
        ),
    };

    ServiceQuota {
        service_id: service_id.into(),
        display_name: display_name.into(),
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
    }
}

pub fn parse_siliconflow_info(
    raw: &str,
    currency: &str,
    now: i64,
) -> Result<(ServiceQuota, Option<String>)> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid SiliconFlow JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let total = data
        .get("totalBalance")
        .or_else(|| data.get("balance"))
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("SiliconFlow 响应缺少 totalBalance"))?;
    let charge = data.get("chargeBalance").and_then(value_as_f64);
    let gift = data.get("balance").and_then(value_as_f64);
    let email = data
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);
    let sym = currency_symbol(currency);
    let display = format!("{sym}{total:.2}");
    let note = match (charge, gift) {
        (Some(c), Some(g)) => format!("充值余额 {sym}{c:.2} · 赠金余额 {sym}{g:.2}。"),
        _ => "API 按量计费账户，展示真实总可用余额。".into(),
    };

    Ok((
        ServiceQuota {
            service_id: "siliconflow_balance".into(),
            display_name: "硅基流动 API 余额".into(),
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
                currency: Some(currency.into()),
                budget_limit: None,
            }),
            shared_note: Some(note),
            fetched_at: now,
            error_kind: None,
            retry_after_secs: None,
        },
        email,
    ))
}

pub fn parse_one_api_billing(
    sub_raw: &str,
    usage_raw: Option<&str>,
    label: &str,
    now: i64,
) -> Result<ServiceQuota> {
    let sub: serde_json::Value =
        serde_json::from_str(sub_raw).map_err(|e| anyhow!("invalid billing subscription JSON: {e}"))?;
    let hard_limit = sub
        .get("hard_limit_usd")
        .or_else(|| sub.get("soft_limit_usd"))
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("网关响应缺少 hard_limit_usd"))?;
    let access_until = sub
        .get("access_until")
        .and_then(|v| v.as_i64())
        .filter(|ts| *ts > 0);

    let used_usd = usage_raw
        .and_then(|r| serde_json::from_str::<serde_json::Value>(r).ok())
        .and_then(|u| u.get("total_usage").and_then(value_as_f64))
        .map(|cents| (cents / 100.0).max(0.0))
        .unwrap_or(0.0);

    let rem = (hard_limit - used_usd).max(0.0);
    let unlimited = hard_limit >= 100_000_000.0;
    let display = if unlimited {
        format!("已用 ${used_usd:.2}")
    } else {
        format!("${rem:.2}")
    };

    let windows = if !unlimited && hard_limit > 0.0 {
        let rem_pct = (((rem / hard_limit) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0;
        vec![QuotaWindow {
            id: "one_api_quota".into(),
            label: format!("剩余额度 ({display} / ${hard_limit:.2})"),
            remaining_percent: rem_pct,
            used_percent: ((100.0 - rem_pct) * 10.0).round() / 10.0,
            window_seconds: None,
            resets_at: access_until,
            is_shared: false,
        }]
    } else {
        Vec::new()
    };

    Ok(ServiceQuota {
        service_id: "one_api_billing".into(),
        display_name: label.to_string(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: unlimited || rem > 0.0,
            unlimited,
            balance: Some(format!("{rem:.2}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(if unlimited { used_usd } else { rem }),
            currency: Some("USD".into()),
            budget_limit: if unlimited { None } else { Some(hard_limit) },
        }),
        shared_note: Some("通过 OpenAI 兼容 Billing 接口获取。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_one_api_self(raw: &str, label: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid /api/user/self JSON: {e}"))?;
    let data = val.get("data").unwrap_or(&val);
    let quota_raw = data
        .get("quota")
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("/api/user/self 响应缺少 data.quota"))?;
    let used_raw = data.get("used_quota").and_then(value_as_f64).unwrap_or(0.0);
    // Standard One-API / New-API convention: 500,000 quota units = $1 USD.
    let rem_usd = (quota_raw / 500_000.0).max(0.0);
    let used_usd = (used_raw / 500_000.0).max(0.0);
    let total_usd = rem_usd + used_usd;
    let display = format!("${rem_usd:.2}");

    let windows = if total_usd > 0.0 {
        let rem_pct = (((rem_usd / total_usd) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0;
        vec![QuotaWindow {
            id: "one_api_self_quota".into(),
            label: format!("剩余额度 ({display} / ${total_usd:.2})"),
            remaining_percent: rem_pct,
            used_percent: ((100.0 - rem_pct) * 10.0).round() / 10.0,
            window_seconds: None,
            resets_at: None,
            is_shared: false,
        }]
    } else {
        Vec::new()
    };

    Ok(ServiceQuota {
        service_id: "one_api_billing".into(),
        display_name: label.to_string(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: rem_usd > 0.0,
            unlimited: false,
            balance: Some(format!("{rem_usd:.2}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(rem_usd),
            currency: Some("USD".into()),
            budget_limit: if total_usd > 0.0 { Some(total_usd) } else { None },
        }),
        shared_note: Some("通过 One-API / New-API /api/user/self 获取（按 500k = $1 换算）。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_openai_org_costs(raw: &str, budget_usd: Option<f64>, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid OpenAI costs JSON: {e}"))?;
    let data = val
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("OpenAI Org Costs 响应缺少 data 数组"))?;
    let mut spent = 0.0;
    for bucket in data {
        if let Some(results) = bucket.get("results").and_then(|v| v.as_array()) {
            for r in results {
                if let Some(v) = r.get("amount").and_then(|a| a.get("value")).and_then(value_as_f64) {
                    spent += v;
                }
            }
        } else if let Some(v) = bucket.get("amount").and_then(|a| a.get("value")).and_then(value_as_f64) {
            spent += v;
        }
    }
    Ok(build_spend_service_quota(
        "openai_org_costs",
        "OpenAI API 本月消费",
        spent,
        budget_usd,
        "官方 Organization Costs API。",
        now,
    ))
}

pub fn parse_anthropic_cost_report(
    raw: &str,
    budget_usd: Option<f64>,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Anthropic cost report JSON: {e}"))?;
    let data = val
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("Anthropic Cost Report 响应缺少 data 数组"))?;
    let mut spent = 0.0;
    for bucket in data {
        if let Some(results) = bucket.get("results").and_then(|v| v.as_array()) {
            for r in results {
                if let Some(cents) = r.get("cost_cents").and_then(value_as_f64) {
                    spent += cents / 100.0;
                } else if let Some(amt) = r.get("amount").and_then(value_as_f64) {
                    spent += amt;
                }
            }
        } else if let Some(cents) = bucket.get("cost_cents").and_then(value_as_f64) {
            spent += cents / 100.0;
        } else if let Some(amt) = bucket.get("amount").and_then(value_as_f64) {
            spent += amt;
        }
    }
    Ok(build_spend_service_quota(
        "anthropic_org_costs",
        "Anthropic API 本月消费",
        spent,
        budget_usd,
        "官方 Admin Cost Report API。",
        now,
    ))
}

pub fn parse_mistral_admin_usage(
    raw: &str,
    budget_usd: Option<f64>,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Mistral usage JSON: {e}"))?;
    let spent = val
        .get("total_cost")
        .or_else(|| val.get("cost_usd"))
        .and_then(value_as_f64)
        .or_else(|| {
            val.get("data").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        item.get("cost")
                            .or_else(|| item.get("total_cost"))
                            .and_then(value_as_f64)
                    })
                    .sum::<f64>()
            })
        })
        .ok_or_else(|| anyhow!("Mistral Admin 响应缺少成本字段"))?;
    Ok(build_spend_service_quota(
        "mistral_admin_usage",
        "Mistral AI 本月消费",
        spent,
        budget_usd,
        "官方 Mistral Admin Usage API。",
        now,
    ))
}

pub fn parse_perplexity_usage(
    raw: &str,
    budget_usd: Option<f64>,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Perplexity usage JSON: {e}"))?;
    let data = val
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("Perplexity 响应缺少 data 数组"))?;
    let spent: f64 = data
        .iter()
        .filter_map(|item| item.get("total").and_then(value_as_f64))
        .sum();
    Ok(build_spend_service_quota(
        "perplexity_usage",
        "Perplexity API 本月消费",
        spent,
        budget_usd,
        "官方 Analytics Usage API。",
        now,
    ))
}

pub fn parse_together_usage(
    raw: &str,
    budget_usd: Option<f64>,
    now: i64,
) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Together usage JSON: {e}"))?;
    let spent = val
        .get("total_cost")
        .or_else(|| val.get("usage_usd"))
        .and_then(value_as_f64)
        .or_else(|| {
            val.get("data").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        item.get("cost")
                            .or_else(|| item.get("amount"))
                            .and_then(value_as_f64)
                    })
                    .sum::<f64>()
            })
        })
        .ok_or_else(|| anyhow!("Together 响应缺少账单字段"))?;
    Ok(build_spend_service_quota(
        "together_usage",
        "Together AI 本月消费",
        spent,
        budget_usd,
        "官方 Billing Usage API。",
        now,
    ))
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
        error_kind: None,
        retry_after_secs: None,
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
        error_kind: None,
        retry_after_secs: None,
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
        error_kind: None,
        retry_after_secs: None,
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
        error_kind: None,
        retry_after_secs: None,
    })
}

pub async fn fetch_one_api_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let Some(base) = account
        .custom_endpoint
        .as_deref()
        .and_then(normalize_gateway_base)
    else {
        return (
            vec![ServiceQuota::auth_required(
                "one_api_billing",
                &account.label,
                "请在设置中填写有效的网关 Base URL（如 https://api.example.com）",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };
    let Some(api_key) = secrets::load_api_key_secret("one_api", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                "one_api_billing",
                &account.label,
                "未配置 API Key / Access Token",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };

    let sub_url = format!("{base}/v1/dashboard/billing/subscription");
    let start_date = month_start_utc().format("%Y-%m-%d").to_string();
    let end_date = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let usage_url = format!("{base}/v1/dashboard/billing/usage?start_date={start_date}&end_date={end_date}");

    if let Ok(sub_resp) = client
        .get(&sub_url)
        .bearer_auth(api_key.trim())
        .header("Accept", "application/json")
        .send()
        .await
    {
        if sub_resp.status().is_success() {
            if let Ok(sub_raw) = sub_resp.text().await {
                let usage_raw = match client
                    .get(&usage_url)
                    .bearer_auth(api_key.trim())
                    .header("Accept", "application/json")
                    .send()
                    .await
                {
                    Ok(ur) if ur.status().is_success() => ur.text().await.ok(),
                    _ => None,
                };
                if let Ok(sq) =
                    parse_one_api_billing(&sub_raw, usage_raw.as_deref(), &account.label, now)
                {
                    return (vec![sq], None, None, true, None);
                }
            }
        }
    }

    // Fallback to New-API / One-API `/api/user/self`
    let self_url = format!("{base}/api/user/self");
    let mut req = client
        .get(&self_url)
        .bearer_auth(api_key.trim())
        .header("Accept", "application/json");
    if let Some(uid) = account
        .custom_json_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        req = req.header("New-Api-User", uid);
    }

    match req.send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(raw) => match parse_one_api_self(&raw, &account.label, now) {
                Ok(sq) => (vec![sq], None, None, true, None),
                Err(e) => {
                    let msg = e.to_string();
                    (
                        vec![ServiceQuota::error("one_api_billing", &account.label, msg.clone(), now)],
                        None,
                        None,
                        true,
                        Some(msg),
                    )
                }
            },
            Err(e) => {
                let msg = e.to_string();
                (
                    vec![ServiceQuota::error("one_api_billing", &account.label, msg.clone(), now)],
                    None,
                    None,
                    true,
                    Some(msg),
                )
            }
        },
        Ok(resp) => {
            let msg = format!("网关返回 HTTP {}（billing 与 /api/user/self 均不可用）", resp.status().as_u16());
            (
                vec![ServiceQuota::error("one_api_billing", &account.label, msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            )
        }
        Err(e) => {
            let msg = format!("网关请求失败: {e}");
            (
                vec![ServiceQuota::error("one_api_billing", &account.label, msg.clone(), now)],
                None,
                None,
                true,
                Some(msg),
            )
        }
    }
}

fn extract_manus_session_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.split(';').find_map(|part| {
        let p = part.trim();
        p.strip_prefix("session_id=")
    }) {
        return rest.trim().to_string();
    }
    trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

pub fn parse_manus_credits(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Manus credits JSON: {e}"))?;
    let total = val
        .get("totalCredits")
        .or_else(|| val.get("total_credits"))
        .and_then(value_as_f64)
        .unwrap_or(0.0);
    let refresh = val
        .get("refreshCredits")
        .or_else(|| val.get("refresh_credits"))
        .and_then(value_as_f64);
    let max_refresh = val
        .get("maxRefreshCredits")
        .or_else(|| val.get("max_refresh_credits"))
        .and_then(value_as_f64);
    let pro_monthly = val
        .get("proMonthlyCredits")
        .or_else(|| val.get("pro_monthly_credits"))
        .and_then(value_as_f64)
        .unwrap_or(0.0);
    let periodic = val
        .get("periodicCredits")
        .or_else(|| val.get("periodic_credits"))
        .and_then(value_as_f64)
        .unwrap_or(0.0);
    let next_refresh = val
        .get("nextRefreshTime")
        .or_else(|| val.get("next_refresh_time"))
        .and_then(|v| match v {
            serde_json::Value::String(s) => crate::providers::parse_rfc3339_to_unix(s),
            serde_json::Value::Number(n) => n.as_i64().map(|t| if t > 10_000_000_000 { t / 1000 } else { t }),
            _ => None,
        });

    let mut windows = Vec::new();
    if let (Some(r), Some(max_r)) = (refresh, max_refresh) {
        if max_r > 0.0 && max_r.is_finite() && r.is_finite() {
            let pct = (((r / max_r) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0;
            windows.push(QuotaWindow {
                id: "manus_refresh".into(),
                label: "每日刷新积分".into(),
                remaining_percent: pct,
                used_percent: ((100.0 - pct) * 10.0).round() / 10.0,
                window_seconds: Some(86_400),
                resets_at: next_refresh,
                is_shared: false,
            });
        }
    }

    let display = format!("{total:.0} 积分");
    let note = if pro_monthly > 0.0 || periodic > 0.0 {
        Some(format!(
            "含月度积分 {pro_monthly:.0} · 周期积分 {periodic:.0}"
        ))
    } else {
        None
    };

    Ok(ServiceQuota {
        service_id: "manus_credits".into(),
        display_name: "Cue / Manus 积分".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: total > 0.0,
            unlimited: false,
            balance: Some(format!("{total:.0}")),
            reset_credits_available: None,
            balance_display: Some(display),
            balance_amount: Some(total),
            currency: Some("credits".into()),
            budget_limit: max_refresh,
        }),
        shared_note: note,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_poe_balance(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid Poe balance JSON: {e}"))?;
    let points = val
        .get("current_point_balance")
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("Poe 响应缺少 current_point_balance"))?;
    Ok(ServiceQuota {
        service_id: "poe_points".into(),
        display_name: "Poe 计算点数".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows: Vec::new(),
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: points > 0.0,
            unlimited: false,
            balance: Some(format!("{points:.0}")),
            reset_credits_available: None,
            balance_display: Some(format!("{points:.0} pts")),
            balance_amount: Some(points),
            currency: Some("pts".into()),
            budget_limit: None,
        }),
        shared_note: None,
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

/// Parses xAI Management API prepaid balance (`total.val` is inverted USD cents as string: `"-1000"` => `$10.00` remaining).
pub fn parse_xai_prepaid_balance(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid xAI balance JSON: {e}"))?;
    let cents = val
        .get("total")
        .and_then(|t| t.get("val"))
        .or_else(|| val.get("balance").and_then(|b| b.get("val")))
        .or_else(|| val.get("val"))
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("xAI 账单响应缺少 total.val 字段"))?;
    // xAI ledger encodes prepaid credit as a negative liability in integer USD cents.
    let remaining_usd = (-cents / 100.0).max(0.0);
    Ok(ServiceQuota {
        service_id: "xai_api_balance".into(),
        display_name: "xAI API 预付余额".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows: Vec::new(),
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: remaining_usd > 0.0,
            unlimited: false,
            balance: Some(format!("{remaining_usd:.2}")),
            reset_credits_available: None,
            balance_display: Some(format!("${remaining_usd:.2}")),
            balance_amount: Some(remaining_usd),
            currency: Some("USD".into()),
            budget_limit: None,
        }),
        shared_note: Some("来自 xAI Management API（独立于 SuperGrok / Grok Build 订阅额度）。".into()),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub fn parse_elevenlabs_subscription(raw: &str, now: i64) -> Result<ServiceQuota> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| anyhow!("invalid ElevenLabs JSON: {e}"))?;
    let used = val
        .get("character_count")
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("ElevenLabs 响应缺少 character_count"))?;
    let limit = val
        .get("character_limit")
        .and_then(value_as_f64)
        .ok_or_else(|| anyhow!("ElevenLabs 响应缺少 character_limit"))?;
    let reset = val
        .get("next_character_count_reset_unix")
        .and_then(|v| v.as_i64())
        .filter(|t| *t > 0);
    let tier = val
        .get("tier")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let rem = (limit - used).max(0.0);
    let rem_pct = if limit > 0.0 {
        (((rem / limit) * 100.0).clamp(0.0, 100.0) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let windows = if limit > 0.0 {
        vec![QuotaWindow {
            id: "elevenlabs_chars".into(),
            label: "本月字符配额".into(),
            remaining_percent: rem_pct,
            used_percent: ((100.0 - rem_pct) * 10.0).round() / 10.0,
            window_seconds: Some(30 * 86_400),
            resets_at: reset,
            is_shared: false,
        }]
    } else {
        Vec::new()
    };
    Ok(ServiceQuota {
        service_id: "elevenlabs_chars".into(),
        display_name: "ElevenLabs 字符配额".into(),
        status: QuotaStatus::Live,
        provenance: QuotaProvenance::OfficialApi,
        status_reason: None,
        windows,
        models: Vec::new(),
        credits: Some(CreditsInfo {
            has_credits: rem > 0.0,
            unlimited: false,
            balance: Some(format!("{rem:.0}")),
            reset_credits_available: None,
            balance_display: Some(format!("{rem:.0} 字")),
            balance_amount: Some(rem),
            currency: Some("chars".into()),
            budget_limit: Some(limit),
        }),
        shared_note: tier.map(|t| format!("当前档位：{t} · 已用 {used:.0} / {limit:.0} 字。")),
        fetched_at: now,
        error_kind: None,
        retry_after_secs: None,
    })
}

pub async fn fetch_manus_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    let now = now_unix();
    let Some(raw_token) = secrets::load_api_key_secret("manus", &account.id)
        .ok()
        .flatten()
    else {
        return (
            vec![ServiceQuota::auth_required(
                "manus_credits",
                "Cue / Manus 积分",
                "未配置 session_id：请在设置中粘贴 Manus session_id 或完整 Cookie",
                now,
            )],
            None,
            None,
            false,
            None,
        );
    };
    let session = extract_manus_session_token(&raw_token);
    let resp = match client
        .post("https://api.manus.im/user.v1.UserService/GetAvailableCredits")
        .bearer_auth(&session)
        .header("Accept", "application/json")
        .json(&serde_json::json!({}))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("网络请求失败: {e}");
            return (
                vec![ServiceQuota::error(
                    "manus_credits",
                    "Cue / Manus 积分",
                    msg.clone(),
                    now,
                )],
                None,
                None,
                true,
                Some(msg),
            );
        }
    };
    if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        return (
            vec![ServiceQuota::auth_required(
                "manus_credits",
                "Cue / Manus 积分",
                "Manus session_id 已失效，请重新粘贴 Cookie",
                now,
            )],
            None,
            None,
            true,
            Some(format!("HTTP {}", resp.status().as_u16())),
        );
    }
    if !resp.status().is_success() {
        let msg = format!("Cue / Manus 返回 HTTP {}", resp.status().as_u16());
        return (
            vec![ServiceQuota::error(
                "manus_credits",
                "Cue / Manus 积分",
                msg.clone(),
                now,
            )],
            None,
            None,
            true,
            Some(msg),
        );
    }
    let raw = resp.text().await.unwrap_or_default();
    match parse_manus_credits(&raw, now) {
        Ok(sq) => (vec![sq], None, None, true, None),
        Err(e) => {
            let msg = e.to_string();
            (
                vec![ServiceQuota::error(
                    "manus_credits",
                    "Cue / Manus 积分",
                    msg.clone(),
                    now,
                )],
                None,
                None,
                true,
                Some(msg),
            )
        }
    }
}

pub async fn fetch_balance_account(
    client: &reqwest::Client,
    account: &AccountConfig,
) -> (Vec<ServiceQuota>, Option<String>, Option<String>, bool, Option<String>) {
    if account.kind == AccountKind::OneApi {
        return fetch_one_api_account(client, account).await;
    }

    let now = now_unix();
    let month_start = month_start_utc();
    let (tag, service_id, display_name, url, currency, auth_header) = match account.kind {
        AccountKind::DeepSeek => (
            "deep_seek",
            "deepseek_balance",
            "DeepSeek API 余额",
            "https://api.deepseek.com/user/balance".to_string(),
            "CNY",
            "bearer",
        ),
        AccountKind::OpenRouter => (
            "open_router",
            "openrouter_credits",
            "OpenRouter Credits",
            "https://openrouter.ai/api/v1/credits".to_string(),
            "USD",
            "bearer",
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
                "bearer",
            )
        }
        AccountKind::SiliconFlow => {
            let is_global = account.region.as_deref() == Some("global");
            (
                "silicon_flow",
                "siliconflow_balance",
                "硅基流动 API 余额",
                if is_global {
                    "https://api.siliconflow.com/v1/user/info".to_string()
                } else {
                    "https://api.siliconflow.cn/v1/user/info".to_string()
                },
                if is_global { "USD" } else { "CNY" },
                "bearer",
            )
        }
        AccountKind::OpenAiApi => (
            "open_ai_api",
            "openai_org_costs",
            "OpenAI API 本月消费",
            format!(
                "https://api.openai.com/v1/organization/costs?start_time={}&limit=31",
                month_start.timestamp()
            ),
            "USD",
            "bearer",
        ),
        AccountKind::AnthropicApi => (
            "anthropic_api",
            "anthropic_org_costs",
            "Anthropic API 本月消费",
            format!(
                "https://api.anthropic.com/v1/organizations/cost_report?starting_at={}&bucket_width=1d",
                month_start.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            ),
            "USD",
            "anthropic",
        ),
        AccountKind::Mistral => (
            "mistral",
            "mistral_admin_usage",
            "Mistral AI 本月消费",
            "https://api.mistral.ai/v1/admin/usage".to_string(),
            "USD",
            "x_api_key",
        ),
        AccountKind::Perplexity => (
            "perplexity",
            "perplexity_usage",
            "Perplexity API 本月消费",
            format!(
                "https://api.perplexity.ai/v1/analytics/computer/usage?bucket_width=1d&dataset=credit_usage&start_time={}",
                month_start.timestamp()
            ),
            "USD",
            "bearer",
        ),
        AccountKind::Together => (
            "together",
            "together_usage",
            "Together AI 本月消费",
            "https://api.together.ai/v1/billing/usage".to_string(),
            "USD",
            "bearer",
        ),
        AccountKind::Poe => (
            "poe",
            "poe_points",
            "Poe 计算点数",
            "https://api.poe.com/usage/current_balance".to_string(),
            "pts",
            "bearer",
        ),
        AccountKind::ElevenLabs => (
            "eleven_labs",
            "elevenlabs_chars",
            "ElevenLabs 字符配额",
            "https://api.elevenlabs.io/v1/user/subscription".to_string(),
            "chars",
            "x_api_key",
        ),
        AccountKind::XaiApi => {
            let team_id = account
                .custom_json_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .unwrap_or("");
            if team_id.is_empty() {
                return (
                    vec![ServiceQuota::auth_required(
                        "xai_api_balance",
                        "xAI API 预付余额",
                        "请在设置中填写 xAI Team ID（在 console.x.ai 账单页查看）与 Management API Key",
                        now,
                    )],
                    None,
                    None,
                    false,
                    None,
                );
            }
            (
                "xai_api",
                "xai_api_balance",
                "xAI API 预付余额",
                format!("https://management-api.x.ai/v1/billing/teams/{team_id}/prepaid/balance"),
                "USD",
                "bearer",
            )
        }
        AccountKind::Custom => {
            let endpoint = account
                .custom_endpoint
                .as_deref()
                .map(str::trim)
                .filter(|s| {
                    s.starts_with("https://")
                        || s.starts_with("http://127.0.0.1")
                        || s.starts_with("http://localhost")
                })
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
            ("custom", "custom_ai", account.label.as_str(), endpoint.to_string(), "", "bearer")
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

    let mut req = client.get(&url).header("Accept", "application/json");
    req = match auth_header {
        "anthropic" => req
            .header("x-api-key", api_key.trim())
            .header("anthropic-version", "2023-06-01"),
        "x_api_key" => req.header("x-api-key", api_key.trim()),
        _ => req.bearer_auth(api_key.trim()),
    };

    let resp = match req.send().await {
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

    let budget = parse_optional_budget(account.custom_unit.as_deref());
    let mut discovered_email = None;
    let parsed = match account.kind {
        AccountKind::DeepSeek => parse_deepseek_balance(&raw, now),
        AccountKind::OpenRouter => parse_openrouter_credits(&raw, now),
        AccountKind::Moonshot => parse_moonshot_balance(&raw, currency, now),
        AccountKind::SiliconFlow => parse_siliconflow_info(&raw, currency, now).map(|(sq, em)| {
            discovered_email = em;
            sq
        }),
        AccountKind::OpenAiApi => parse_openai_org_costs(&raw, budget, now),
        AccountKind::AnthropicApi => parse_anthropic_cost_report(&raw, budget, now),
        AccountKind::Mistral => parse_mistral_admin_usage(&raw, budget, now),
        AccountKind::Perplexity => parse_perplexity_usage(&raw, budget, now),
        AccountKind::Together => parse_together_usage(&raw, budget, now),
        AccountKind::Poe => parse_poe_balance(&raw, now),
        AccountKind::XaiApi => parse_xai_prepaid_balance(&raw, now),
        AccountKind::ElevenLabs => parse_elevenlabs_subscription(&raw, now),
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
        Ok(sq) => (vec![sq], None, discovered_email, true, None),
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

    #[test]
    fn parses_siliconflow_oneapi_and_org_spend_apis() {
        let sf = r#"{"code":20000,"data":{"email":"dev@example.com","balance":"0.88","chargeBalance":"88.00","totalBalance":"88.88"}}"#;
        let (sq_sf, sf_email) = parse_siliconflow_info(sf, "CNY", 1000).unwrap();
        assert_eq!(sf_email.as_deref(), Some("dev@example.com"));
        assert_eq!(sq_sf.credits.unwrap().balance_display.as_deref(), Some("¥88.88"));

        let sub = r#"{"hard_limit_usd":100.0,"access_until":1800000000}"#;
        let usage = r#"{"total_usage":2500.0}"#;
        let sq_gw = parse_one_api_billing(sub, Some(usage), "Relay", 1000).unwrap();
        assert!((sq_gw.windows[0].remaining_percent - 75.0).abs() < 0.1);
        assert_eq!(sq_gw.credits.unwrap().balance_display.as_deref(), Some("$75.00"));

        let self_raw = r#"{"data":{"quota":2500000,"used_quota":2500000}}"#;
        let sq_self = parse_one_api_self(self_raw, "New-API", 1000).unwrap();
        assert!((sq_self.windows[0].remaining_percent - 50.0).abs() < 0.1);
        assert_eq!(sq_self.credits.unwrap().balance_display.as_deref(), Some("$5.00"));

        let oai = r#"{"data":[{"results":[{"amount":{"value":14.5}}]},{"amount":{"value":5.5}}]}"#;
        let sq_oai = parse_openai_org_costs(oai, Some(100.0), 1000).unwrap();
        assert!((sq_oai.windows[0].remaining_percent - 80.0).abs() < 0.1);

        let ant = r#"{"data":[{"cost_cents":"1250"},{"results":[{"amount":7.5}]}]}"#;
        let sq_ant = parse_anthropic_cost_report(ant, None, 1000).unwrap();
        assert!(sq_ant.windows.is_empty());
        assert_eq!(sq_ant.credits.unwrap().balance_display.as_deref(), Some("已用 $20.00"));

        let mis = r#"{"total_cost":12.4}"#;
        assert_eq!(
            parse_mistral_admin_usage(mis, None, 1000)
                .unwrap()
                .credits
                .unwrap()
                .balance_display
                .as_deref(),
            Some("已用 $12.40")
        );

        let pplx = r#"{"data":[{"total":3.25},{"total":1.75}]}"#;
        let sq_pplx = parse_perplexity_usage(pplx, Some(20.0), 1000).unwrap();
        assert!((sq_pplx.windows[0].remaining_percent - 75.0).abs() < 0.1);

        let tog = r#"{"data":[{"cost":8.0},{"cost":2.0}]}"#;
        let sq_tog = parse_together_usage(tog, Some(40.0), 1000).unwrap();
        assert!((sq_tog.windows[0].remaining_percent - 75.0).abs() < 0.1);
    }

    #[test]
    fn parses_manus_poe_xai_api_and_elevenlabs() {
        let manus = r#"{"totalCredits":1250,"proMonthlyCredits":1000,"periodicCredits":250,"refreshCredits":180,"maxRefreshCredits":300,"nextRefreshTime":"2026-12-21T00:00:00Z"}"#;
        let sq_m = parse_manus_credits(manus, 1000).unwrap();
        assert_eq!(sq_m.credits.unwrap().balance_display.as_deref(), Some("1250 积分"));
        assert!((sq_m.windows[0].remaining_percent - 60.0).abs() < 0.1);
        assert_eq!(extract_manus_session_token("foo=bar; session_id=abc123; path=/"), "abc123");

        let poe = r#"{"current_point_balance":4200}"#;
        let sq_p = parse_poe_balance(poe, 1000).unwrap();
        assert_eq!(sq_p.credits.unwrap().balance_display.as_deref(), Some("4200 pts"));

        let xai = r#"{"total":{"val":"-1525"}}"#;
        let sq_x = parse_xai_prepaid_balance(xai, 1000).unwrap();
        assert_eq!(sq_x.credits.unwrap().balance_display.as_deref(), Some("$15.25"));

        let el = r#"{"tier":"creator","character_count":25000,"character_limit":100000,"next_character_count_reset_unix":1800000000}"#;
        let sq_e = parse_elevenlabs_subscription(el, 1000).unwrap();
        assert!((sq_e.windows[0].remaining_percent - 75.0).abs() < 0.1);
        assert_eq!(sq_e.credits.unwrap().balance_display.as_deref(), Some("75000 字"));
    }
}
