use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

const PUBLIC_KEY_BYTES: [u8; 32] = [0xca, 0xf2, 0x4b, 0xf6, 0xf3, 0xfa, 0x99, 0xd0, 0xbc, 0xc4, 0xab, 0xf3, 0x20, 0x0a, 0x36, 0xff, 0xb6, 0x4f, 0x98, 0xde, 0x1b, 0x32, 0x42, 0xe6, 0x6f, 0x5b, 0x93, 0x94, 0x33, 0xc5, 0xe6, 0x1b];

pub fn get_hardware_id() -> String {
    let comp = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".to_string());
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "USER".to_string());
    let proc_id = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "CPU".to_string());
    let raw = format!("{}|{}|{}", comp, user, proc_id);

    let mut hasher = DefaultHasher::new();
    raw.hash(&mut hasher);
    let h = hasher.finish();
    format!("SWAG-{:04X}-{:04X}", (h >> 16) & 0xFFFF, h & 0xFFFF)
}

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_msk_datetime(unix_secs: u64) -> String {
    let local_secs = unix_secs + 3 * 3600; // MSK (UTC+3)
    let days = (local_secs / 86400) as i64;
    let rem = local_secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    if year >= 2500 {
        "на 666 лет".to_string()
    } else {
        format!("до {:02}.{:02}.{} {:02}:{:02}", d, m, year, hour, min)
    }
}

pub fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() != 128 {
        return None;
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).ok())
        .collect()
}

pub fn check_license(hwid: &str, input_key: &str) -> Option<String> {
    let trimmed = input_key.trim().to_uppercase();
    let parts: Vec<&str> = trimmed.splitn(2, '-').collect();
    if parts.len() != 2 {
        return None;
    }

    let exp_str = parts[0].trim();
    let sig_hex = parts[1].trim();
    let exp_ts: u64 = exp_str.parse().ok()?;

    if exp_ts <= now_unix_secs() {
        return None; // Время действия ключа истекло
    }

    let payload = format!("{}:{}", hwid.trim().to_uppercase(), exp_str);
    let sig_bytes = decode_hex(sig_hex)?;
    let sig_array: [u8; 64] = sig_bytes.try_into().ok()?;
    let signature = Signature::from_bytes(&sig_array);
    let verifying_key = VerifyingKey::from_bytes(&PUBLIC_KEY_BYTES).ok()?;

    if verifying_key.verify(payload.as_bytes(), &signature).is_ok() {
        Some(format_msk_datetime(exp_ts))
    } else {
        None
    }
}

pub fn load_saved_key() -> String {
    let output = Command::new("reg.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["query", r"HKCU\Software\Optiswagic", "/v", "ProKey"])
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.contains("ProKey") {
                    if let Some(val) = line.split_whitespace().last() {
                        return val.trim().to_string();
                    }
                }
            }
        }
    }
    String::new()
}

pub fn save_key_to_registry(key: &str) {
    let clean = key.trim().to_uppercase();
    let _ = Command::new("reg.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "add",
            r"HKCU\Software\Optiswagic",
            "/v",
            "ProKey",
            "/t",
            "REG_SZ",
            "/d",
            &clean,
            "/f",
        ])
        .output();
}