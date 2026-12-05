use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::*;

static WRITE_ERR_LOGGED: AtomicBool = AtomicBool::new(false);

pub fn read_str(dir: &str, node: &str) -> String {
    fs::read_to_string(format!("{dir}/{node}"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn read_num(dir: &str, node: &str) -> i64 {
    read_str(dir, node).parse().unwrap_or(0)
}

fn write_path(path: &str, val: i64) -> bool {
    let p = Path::new(path);
    if !p.exists() {
        return false;
    }
    let s = val.to_string();
    if fs::write(p, &s).is_ok() {
        return true;
    }
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o644));
    fs::write(p, &s).is_ok()
}

pub fn write_node(dir: &str, node: &str, val: i64) {
    let _ = write_path(&format!("{dir}/{node}"), val);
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
    write_node(BAT_PSY, "step_charging_enabled", 0);
    write_node(BAT_PSY, "step_charging_use_jeita", 0);
    apply_thermal_level(LVL_BOOST);
}

pub fn apply_thermal_level(level: i64) -> i64 {
    let max_lvl = [
        read_num(BAT_PSY, "charge_control_limit_max"),
        read_num(BAT_PSY, "system_temp_level_max"),
    ]
    .into_iter()
    .find(|&v| v > 1)
    .unwrap_or(16);

    let safe_lvl = level.clamp(0, (max_lvl - 2).max(1));
    let ok_ccl = write_path(&format!("{BAT_PSY}/charge_control_limit"), safe_lvl);
    let ok_stl = write_path(&format!("{BAT_PSY}/system_temp_level"), safe_lvl);

    if !ok_ccl && !ok_stl && !WRITE_ERR_LOGGED.swap(true, Ordering::Relaxed) {
        log_event("WARN: Gagal menulis charge_control_limit (Permission denied/RO)");
    }
    safe_lvl
}

pub fn reset_pps_session(resume_lvl: i64) -> &'static str {
    let pd_allowed = format!("{USB_PSY}/pd_allowed");
    if Path::new(&pd_allowed).exists() {
        let _ = write_path(&pd_allowed, 0);
        thread::sleep(Duration::from_secs(3));
        apply_thermal_level(resume_lvl);
        let _ = write_path(&pd_allowed, 1);
        thread::sleep(Duration::from_secs(2));
        return "pd_allowed";
    }

    for path in [
        "/sys/class/power_supply/battery/input_suspend",
        "/sys/class/power_supply/main/input_suspend",
        "/sys/class/power_supply/usb/input_suspend",
        "/sys/class/qcom-battery/input_suspend",
    ] {
        if Path::new(path).exists() {
            let _ = write_path(path, 1);
            thread::sleep(Duration::from_secs(3));
            apply_thermal_level(resume_lvl);
            let _ = write_path(path, 0);
            thread::sleep(Duration::from_secs(2));
            return "input_suspend";
        }
    }

    let max_lvl = read_num(BAT_PSY, "charge_control_limit_max");
    if max_lvl > 0 {
        let _ = write_path(&format!("{BAT_PSY}/charge_control_limit"), max_lvl);
        thread::sleep(Duration::from_secs(4));
        apply_thermal_level(resume_lvl);
        thread::sleep(Duration::from_secs(2));
    }
    "ccl_max"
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
