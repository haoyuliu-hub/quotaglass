//! Chromium Native Messaging Host for QuotaGlass Browser Bridge.
//! MIT-adapted from JoshuaWang2211/ai-quota-deck, extended to persist
//! isolated per-slot caches for both Gemini Web (`gemini_u{N}.json`)
//! and Grok Web (`grok_u{N}.json`). Never receives cookies or auth tokens.

use ai_quota_island_lib::providers::gemini_web_bridge::{bridge_data_dir, BridgeSnapshotFile};
use ai_quota_island_lib::providers::grok::GrokBridgeSnapshot;
use std::io::{self, Read, Write};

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

fn write_slot_file(prefix: &str, slot: u8, bytes: &[u8]) -> Result<(), String> {
    let dir = bridge_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("{prefix}_u{slot}.json"));
    let tmp = dir.join(format!("{prefix}_u{slot}.json.tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_alive_heartbeat(ext_version: Option<&str>) -> Result<(), String> {
    let dir = bridge_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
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

fn handle_snapshot(raw: &[u8]) -> Result<(), String> {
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
            write_alive_heartbeat(ver)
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
            if slot > 63 {
                return Err("account slot out of range".into());
            }
            if !snap.payload.ratio5h.is_finite() || !snap.payload.ratio7d.is_finite() {
                return Err("non-finite quota ratio".into());
            }
            let serialized = serde_json::to_vec(&snap).map_err(|e| e.to_string())?;
            write_slot_file("gemini", slot, &serialized)?;
            let _ = write_alive_heartbeat(None);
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
            if slot > 63 {
                return Err("account slot out of range".into());
            }
            let serialized = serde_json::to_vec(&snap).map_err(|e| e.to_string())?;
            write_slot_file("grok", slot, &serialized)?;
            let _ = write_alive_heartbeat(None);
            Ok(())
        }
        _ => Err("unsupported provider".into()),
    }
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
