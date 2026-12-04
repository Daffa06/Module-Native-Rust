use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::*;

pub fn read_str(dir: &str, node: &str) -> String {
    fs::read_to_string(format!("{dir}/{node}"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn read_num(dir: &str, node: &str) -> i64 {
    read_str(dir, node).parse().unwrap_or(0)
}

fn write_path(path: &str, val: i64) {
    if Path::new(path).exists() {
        let _ = fs::write(path, val.to_string());
    }
}

pub fn write_node(dir: &str, node: &str, val: i64) {
    write_path(&format!("{dir}/{node}"), val);
}

pub fn read_battery_temp() -> i64 {
    let raw = read_num(BAT_PSY, "temp");
    if raw >= 100_000 {
        raw / 1000
    } else if raw.abs() >= 100 {
        raw / 10
    } else {
        raw
    }
}

pub fn disable_stock_limiters() {
    for node in [
        "step_charging_enabled",
        "step_charging_use_jeita",
        "system_temp_level",
        "charge_control_limit",
    ] {
        write_node(BAT_PSY, node, 0);
    }
}

pub fn apply_fcc(target_fcc: i64) {
    write_node(BAT_PSY, "system_temp_level", 0);
    for node in FCC_NODES {
        write_path(node, target_fcc);
    }
}

pub fn log_event(msg: &str) {
    if !Path::new("/sdcard").exists() {
        return;
    }
    if let Ok(content) = fs::read_to_string(LOG_FILE) {
        if content.lines().count() >= LOG_MAX_LINES {
            let _ = fs::write(LOG_FILE, "--- Log rotated ---\n");
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(LOG_FILE) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}