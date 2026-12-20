//! CLI smoke-verification binary that validates real live quota retrieval
//! WITHOUT printing or writing any OAuth tokens, emails, or account IDs.

use ai_quota_island_lib::providers::{build_http_client, google_agy_cli, google_cloudcode, openai_codex};
use ai_quota_island_lib::secrets;

#[tokio::main]
async fn main() {
    println!("=== QuotaGlass Live Provider Probe ===");
    let client = build_http_client();

    println!("\n[1] OpenAI (ChatGPT & Codex Unified Pool)");
    match secrets::default_codex_auth_path() {
        Some(path) if path.exists() => match secrets::read_codex_auth_file(&path) {
            Ok(secret) => {
                println!(
                    "  auth.json parsed OK (email_present={}, account_id_present={})",
                    secret.email.is_some(),
                    secret.account_id.is_some()
                );
                match openai_codex::fetch_openai_with_secret(&client, &secret, None).await {
                    Ok((services, plan, _email)) => {
                        println!("  LIVE OK | plan={}", plan.unwrap_or_else(|| "unknown".into()));
                        for svc in services {
                            println!(
                                "  - [{}] status={:?} provenance={:?}",
                                svc.service_id, svc.status, svc.provenance
                            );
                            for w in svc.windows {
                                println!(
                                    "      {} : remaining={:.1}% (used={:.1}%) resets_at={:?} shared={}",
                                    w.label, w.remaining_percent, w.used_percent, w.resets_at, w.is_shared
                                );
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("  LIVE ERROR: {e}");
                        std::process::exit(1);
                    }
                }
            }
            Err(e) => {
                eprintln!("  PARSE ERROR: {e}");
                std::process::exit(1);
            }
        },
        _ => println!("  SKIP: ~/.codex/auth.json not found"),
    }

    println!("\n[2] Google OAuth Client Discovery");
    match google_cloudcode::discover_google_oauth_client() {
        Some(_) => println!("  FOUND Google OAuth client config (redacted)"),
        None => println!("  NOT CONFIGURED (optional for Cloud Code OAuth)"),
    }

    println!("\n[3] Antigravity agy CLI");
    let custom_agy = std::env::args().nth(1);
    match google_agy_cli::locate_agy_binary(custom_agy.as_deref()) {
        Some(bin) => {
            println!("  FOUND binary: {}", bin.display());
            let sq = google_agy_cli::fetch_via_agy_cli(custom_agy.as_deref(), None).await;
            println!(
                "  status={:?} provenance={:?} windows={} reason={}",
                sq.status,
                sq.provenance,
                sq.windows.len(),
                sq.status_reason.unwrap_or_default()
            );
        }
        None => println!("  NOT FOUND on PATH or standard install locations"),
    }

    println!("\n[4] Claude Code Credentials");
    match secrets::default_claude_credentials_path() {
        Some(p) if p.exists() => match secrets::read_claude_credentials_file(&p) {
            Ok(_) => println!("  PARSED OK (claudeAiOauth present)"),
            Err(e) => println!("  INFO: {e}"),
        },
        _ => println!("  SKIP: ~/.claude/.credentials.json not found"),
    }

    println!("\n=== Probe Completed ===");
}
