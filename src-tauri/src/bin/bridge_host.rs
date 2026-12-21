//! Chromium Native Messaging Host for QuotaGlass Browser Bridge.
//! MIT-adapted from JoshuaWang2211/ai-quota-deck, extended to persist
//! isolated per-slot caches for both Gemini Web (`gemini_u{N}.json`)
//! and Grok Web (`grok_u{N}.json`). Never receives cookies or auth tokens.

use ai_quota_island_lib::models::MAX_BROWSER_SLOT;
use ai_quota_island_lib::providers::gemini_web_bridge::{bridge_data_dir, BridgeSnapshotFile};
use ai_quota_island_lib::providers::grok::GrokBridgeSnapshot;
use std::io::{self, Read, Write};
use std::path::Path;

const MAX_MESSAGE_BYTES: usize = 64 * 1024;

fn read_native_message<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let msg_len = u32::from_le_bytes(len_buf) as usize;
    if msg_len == 0 || msg_len > MAX_MESSAGE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid native message size",
        ));
    }
    let mut buf = vec![0u8; msg_len];
    reader.read_exact(&mut buf)?;
    Ok(Some(buf))
}

fn write_native_message<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    let len = (payload.len() as u32).to_le_bytes();
    writer.write_all(&len)?;
    writer.write_all(payload)?;
    writer.flush()
}

fn write_slot_file(dir: &Path, prefix: &str, slot: u8, bytes: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("{prefix}_u{slot}.json"));
    let tmp = dir.join(format!("{prefix}_u{slot}.json.tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_alive_heartbeat(dir: &Path, ext_version: Option<&str>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let now = chrono::Utc::now().timestamp();
    let payload = serde_json::json!({
        "version": 1,
        "last_seen": now,
        "extension_version": ext_version,
    });
    let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let target = dir.join("bridge_alive.json");
    let tmp = dir.join("bridge_alive.json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(())
}

fn handle_snapshot_in_dir(raw: &[u8], dir: &Path) -> Result<(), String> {
    let probe: serde_json::Value =
        serde_json::from_slice(raw).map_err(|e| format!("bad JSON: {e}"))?;
    let provider = probe
        .get("provider")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing provider".to_string())?;

    match provider {
        "ping" => {
            let ver = probe
                .get("payload")
                .and_then(|p| p.get("extension_version"))
                .and_then(|v| v.as_str());
            write_alive_heartbeat(dir, ver)
        }
        "gemini" => {
            let snap: BridgeSnapshotFile =
                serde_json::from_slice(raw).map_err(|e| format!("bad gemini payload: {e}"))?;
            if snap.version != 1 {
                return Err("unsupported version".into());
            }
            let slot: u8 = snap
                .payload
                .account_id
                .parse()
                .map_err(|_| "invalid account slot".to_string())?;
            if slot > MAX_BROWSER_SLOT {
                return Err(format!("account slot out of range (0..={MAX_BROWSER_SLOT})"));
            }
            if !snap.payload.ratio5h.is_finite() || !snap.payload.ratio7d.is_finite() {
                return Err("non-finite quota ratio".into());
            }
            let serialized = serde_json::to_vec(&snap).map_err(|e| e.to_string())?;
            write_slot_file(dir, "gemini", slot, &serialized)?;
            let _ = write_alive_heartbeat(dir, None);
            Ok(())
        }
        "grok" => {
            let snap: GrokBridgeSnapshot =
                serde_json::from_slice(raw).map_err(|e| format!("bad grok payload: {e}"))?;
            if snap.version != 1 {
                return Err("unsupported version".into());
            }
            let slot: u8 = snap
                .payload
                .account_id
                .parse()
                .map_err(|_| "invalid grok account slot".to_string())?;
            if slot != 0 {
                return Err("grok web bridge only supports slot 0".into());
            }
            let serialized = serde_json::to_vec(&snap).map_err(|e| e.to_string())?;
            write_slot_file(dir, "grok", slot, &serialized)?;
            let _ = write_alive_heartbeat(dir, None);
            Ok(())
        }
        _ => Err("unsupported provider".into()),
    }
}

fn handle_snapshot(raw: &[u8]) -> Result<(), String> {
    handle_snapshot_in_dir(raw, &bridge_data_dir())
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    while let Ok(Some(msg)) = read_native_message(&mut reader) {
        let reply = match handle_snapshot(&msg) {
            Ok(()) => br#"{"ok":true}"#.to_vec(),
            Err(e) => serde_json::json!({ "ok": false, "error": e })
                .to_string()
                .into_bytes(),
        };
        if write_native_message(&mut writer, &reply).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn roundtrips_native_messaging_frame() {
        let payload = br#"{"provider":"ping","payload":{"extension_version":"0.8.1"}}"#;
        let mut wire = Vec::new();
        write_native_message(&mut wire, payload).unwrap();
        let mut cursor = Cursor::new(wire);
        let decoded = read_native_message(&mut cursor).unwrap().unwrap();
        assert_eq!(decoded, payload);
        assert!(read_native_message(&mut cursor).unwrap().is_none());
    }

    #[test]
    fn validates_ping_gemini_and_grok_snapshots_against_unified_slot_limits() {
        let dir = std::env::temp_dir().join(format!("qg-bridge-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let ping = br#"{"version":1,"provider":"ping","payload":{"extension_version":"0.8.1"}}"#;
        assert!(handle_snapshot_in_dir(ping, &dir).is_ok());
        assert!(dir.join("bridge_alive.json").exists());

        let gemini_ok = format!(
            r#"{{"version":1,"provider":"gemini","observed_at":1000,"payload":{{"account_id":"{}","ratio5h":0.5,"ratio7d":0.8}}}}"#,
            MAX_BROWSER_SLOT
        );
        assert!(handle_snapshot_in_dir(gemini_ok.as_bytes(), &dir).is_ok());
        assert!(dir.join(format!("gemini_u{MAX_BROWSER_SLOT}.json")).exists());

        let gemini_oob = format!(
            r#"{{"version":1,"provider":"gemini","observed_at":1000,"payload":{{"account_id":"{}","ratio5h":0.5,"ratio7d":0.8}}}}"#,
            MAX_BROWSER_SLOT + 1
        );
        assert!(handle_snapshot_in_dir(gemini_oob.as_bytes(), &dir).is_err());

        let grok_ok = br#"{"version":1,"provider":"grok","observed_at":1000,"payload":{"account_id":"0","used":25.0,"products":[]}}"#;
        assert!(handle_snapshot_in_dir(grok_ok, &dir).is_ok());
        assert!(dir.join("grok_u0.json").exists());

        let grok_slot1 = br#"{"version":1,"provider":"grok","observed_at":1000,"payload":{"account_id":"1","used":25.0,"products":[]}}"#;
        assert!(handle_snapshot_in_dir(grok_slot1, &dir).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
