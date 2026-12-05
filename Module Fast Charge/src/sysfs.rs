use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

pub fn apply_fcc(target_fcc: i64) -> i64 {
    let max_lvl = [
        read_num(BAT_PSY, "charge_control_limit_max"),
        read_num(BAT_PSY, "system_temp_level_max"),
    ]
    .into_iter()
    .find(|&v| v > 1)
    .unwrap_or(0);

    let mut applied_lvl = 0;
    if max_lvl > 1 {
        let safe_max_lvl = ((max_lvl * 65) / 100).max(1);
        let span = (FCC_BOOST - FCC_RESTRICT).max(1);
        let clamped = target_fcc.clamp(FCC_RESTRICT, FCC_BOOST);
        applied_lvl = ((FCC_BOOST - clamped) * safe_max_lvl) / span;

        write_node(BAT_PSY, "charge_control_limit", applied_lvl);
        write_node(BAT_PSY, "system_temp_level", applied_lvl);
    }

    for node in FCC_NODES {
        write_path(node, target_fcc);
    }
    applied_lvl
}

pub fn reset_pps_session() {
    for path in [
        "/sys/class/power_supply/battery/input_suspend",
        "/sys/class/qcom-battery/input_suspend",
        "/sys/class/power_supply/usb/input_suspend",
    ] {
        if Path::new(path).exists() {
            write_path(path, 1);
            thread::sleep(Duration::from_secs(3));
            write_path(path, 0);
            thread::sleep(Duration::from_secs(2));
            return;
        }
    }

    let max_lvl = read_num(BAT_PSY, "charge_control_limit_max");
    if max_lvl > 0 {
        let resume_lvl = ((max_lvl * 50) / 100).max(1);
        write_node(BAT_PSY, "charge_control_limit", max_lvl);
        thread::sleep(Duration::from_secs(4));
        write_node(BAT_PSY, "charge_control_limit", resume_lvl);
        thread::sleep(Duration::from_secs(2));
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
