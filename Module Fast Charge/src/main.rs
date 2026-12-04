mod charger;
mod config;
mod sysfs;

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use charger::{detect_and_calibrate, update_charging, Session};
use config::*;
use sysfs::*;

fn main() {
    for _ in 0..30 {
        if Path::new("/sdcard/Android").exists() {
            break;
        }
        thread::sleep(Duration::from_secs(2));
    }

    log_event("FastCharge Native Rust Daemon v3 Started");
    disable_stock_limiters();

    let mut session: Option<Session> = None;
    let mut overheat_cnt = 0;
    let mut last_log: Option<Instant> = None;

    loop {
        if read_num(USB_PSY, "online") != 1 {
            if let Some(old) = session.take() {
                log_event(&format!("Charger unplugged (was {})", old.mode.label()));
                overheat_cnt = 0;
                last_log = None;
            }
            thread::sleep(Duration::from_secs(10));
            continue;
        }

        if session.is_none() {
            session = detect_and_calibrate();
            if session.is_none() {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        }

        if let Some(ref s) = session {
            if let Some(status) = update_charging(s, &mut overheat_cnt) {
                let due = last_log
                    .map_or(true, |t| t.elapsed() >= Duration::from_secs(LOG_INTERVAL_SECS));
                if due {
                    last_log = Some(Instant::now());
                    log_event(&status);
                }
            }
        }

        thread::sleep(Duration::from_secs(3));
    }
}