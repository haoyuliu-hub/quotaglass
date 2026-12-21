pub mod api_balance;
pub mod claude;
pub mod coding_plans;
pub mod copilot;
pub mod gemini_web_bridge;
pub mod google_agy_cli;
pub mod google_cloudcode;
pub mod grok;
pub mod muse;
pub mod openai_codex;

use std::time::Duration;

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .gzip(true)
        .user_agent(concat!("QuotaGlass/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest rustls client should build")
}

pub fn parse_rfc3339_to_unix(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.timestamp())
}
