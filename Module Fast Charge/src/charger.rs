use std::thread;
use std::time::Duration;

use crate::config::*;
use crate::sysfs::*;

const TYPEC_PORT: &str = "/sys/class/typec/port0";
const CP_PSY: &str = "/sys/class/power_supply/bq2597x-standalone";

pub enum ChargerMode {
    ChargePump,
    Pd,
    Qc(String),
    Dcp(String),
    Pc(String),
}

impl ChargerMode {
    pub fn label(&self) -> String {
        match self {
            Self::ChargePump => "CP_TURBO".into(),
            Self::Pd => "USB_PD".into(),
            Self::Qc(t) => format!("QC({t})"),
            Self::Dcp(t) => format!("DCP({t})"),
            Self::Pc(t) => format!("PC({t})"),
        }
    }
}

pub struct Session {
    pub mode: ChargerMode,
    pub locked_icl: i64,
}

fn is_charge_pump_active(v_usb: i64, i_max: i64) -> bool {
    let cp_en = read_num(CP_PSY, "charging_enabled") == 1
        || read_num(CP_PSY, "battery_charging_enabled") == 1;
    let buck_bypassed = v_usb >= 6_500_000 && i_max > 0 && i_max <= 500_000;
    cp_en || buck_bypassed
}

pub fn detect_and_calibrate() -> Option<Session> {
    thread::sleep(Duration::from_secs(4));
    if read_num(USB_PSY, "online") != 1 {
        return None;
    }

    let usb_type = read_str(USB_PSY, "type");
    let typec_mode = read_str(TYPEC_PORT, "power_operation_mode");
    let qc_type = read_num(USB_PSY, "quick_charge_type");
    let v_usb = read_num(USB_PSY, "voltage_now");
    let i_max = read_num(USB_PSY, "current_max");

    // 1. Charge Pump 2:1 enable
    // Don't calculate FCC from usb/current_max (50mA)
    if is_charge_pump_active(v_usb, i_max) {
        log_event(&format!(
            "Detected CP_TURBO (type={usb_type}, typec={typec_mode}) | VBUS={}mV | BuckICL={}mA",
            v_usb / 1000,
            i_max / 1000
        ));
        return Some(Session {
            mode: ChargerMode::ChargePump,
            locked_icl: -1,
        });
    }

    // 2. Charger USB C-to-C
    if typec_mode == "usb_power_delivery" {
        let icl = if i_max > 500_000 { i_max } else { 2_000_000 };
        log_event(&format!(
            "Detected USB_PD (type={usb_type}, typec={typec_mode}) | VBUS={}mV | Negotiated ICL={}mA",
            v_usb / 1000,
            icl / 1000
        ));
        return Some(Session {
            mode: ChargerMode::Pd,
            locked_icl: icl,
        });
    }

    // 3. Charger USB A-to-C Quick Charge non-CP
    if qc_type >= 1 || v_usb >= 7_500_000 {
        let mut cur_icl = if i_max >= 1_000_000 { i_max } else { 1_500_000 };

        apply_fcc(FCC_FAST);
        thread::sleep(Duration::from_secs(1));

        let v_base = read_num(USB_PSY, "voltage_now");
        let i_now_max = read_num(USB_PSY, "current_max");

        // If charge pump enable after FCC open, Switch to mode CP
        if is_charge_pump_active(v_base, i_now_max) {
            log_event(&format!(
                "Switched to CP_TURBO | VBUS={}mV | BuckICL={}mA",
                v_base / 1000,
                i_now_max / 1000
            ));
            return Some(Session {
                mode: ChargerMode::ChargePump,
                locked_icl: -1,
            });
        }

        // Soft ramp-up if voltage on fast charge (>= 7.5V)
        if v_base >= 7_500_000 {
            while cur_icl < QC_MAX_ICL {
                let next = (cur_icl + QC_STEP_ICL).min(QC_MAX_ICL);
                write_node(USB_PSY, "current_max", next);
                thread::sleep(Duration::from_secs(2));

                if read_num(USB_PSY, "online") != 1 {
                    return None;
                }
                let v_now = read_num(USB_PSY, "voltage_now");
                let drop = v_base - v_now;
                let limited = read_num(BAT_PSY, "input_current_limited") == 1;

                if drop > QC_VBUS_DROP_UV || limited {
                    cur_icl = (cur_icl - QC_STEP_ICL).max(1_500_000);
                    write_node(USB_PSY, "current_max", cur_icl);
                    break;
                }
                cur_icl = next;
            }
        }

        let mode = ChargerMode::Qc(format!("QC{qc_type}"));
        log_event(&format!(
            "Detected {} (type={usb_type}) | BaseV={}mV | Locked ICL={}mA",
            mode.label(),
            v_base / 1000,
            cur_icl / 1000
        ));
        return Some(Session {
            mode,
            locked_icl: cur_icl,
        });
    }

    // 4. Adapter 5V (Wall adapter non-QC)
    if usb_type.contains("DCP") || i_max >= 1_200_000 {
        let icl = i_max.clamp(1_000_000, 2_000_000);
        let mode = ChargerMode::Dcp(usb_type);
        log_event(&format!(
            "Detected {} | VBUS={}mV | Safe ICL={}mA",
            mode.label(),
            v_usb / 1000,
            icl / 1000
        ));
        return Some(Session {
            mode,
            locked_icl: icl,
        });
    }

    // 5. Port USB PC / Laptop (Pass-through)
    let mode = ChargerMode::Pc(usb_type);
    log_event(&format!(
        "Detected {} - Pass-through | typec={typec_mode} | VBUS={}mV | IMAX={}mA",
        mode.label(),
        v_usb / 1000,
        i_max / 1000
    ));
    Some(Session {
        mode,
        locked_icl: 0,
    })
}

pub fn update_charging(session: &Session, overheat_cnt: &mut u32) -> Option<String> {
    if session.locked_icl == 0 {
        return None;
    }

    let temp = read_battery_temp();
    let soc = read_num(BAT_PSY, "capacity");
    let v_usb = read_num(USB_PSY, "voltage_now");
    let v_bat = read_num(BAT_PSY, "voltage_now");
    let i_max_now = read_num(USB_PSY, "current_max");
    let i_bat_ma = read_num(BAT_PSY, "current_now").abs() / 1000;

    let v_usb_mv = (if v_usb < 4_500_000 { 5_000_000 } else { v_usb }) / 1000;
    let v_bat_mv = (if v_bat < 3_200_000 { 4_000_000 } else { v_bat }) / 1000;

    let (mut zone, mut thermal_fcc) = if temp >= TEMP_OVERHEAT {
        if *overheat_cnt == 0 {
            log_event(&format!(
                "OVERHEAT: Temp {temp}C! Cooldown to {}mA until <={TEMP_RECOVER}C.",
                FCC_RESTRICT / 1000
            ));
        }
        *overheat_cnt = 1;
        ("OVERHEAT", FCC_RESTRICT)
    } else if *overheat_cnt > 0 {
        if temp <= TEMP_RECOVER {
            *overheat_cnt = 0;
            log_event(&format!(
                "COOLDOWN done (Temp {temp}C), back to normal phase."
            ));
            ("WARM", FCC_WARM)
        } else {
            ("COOLDOWN", FCC_RESTRICT)
        }
    } else if temp < TEMP_TOO_COLD {
        ("TOO_COLD", FCC_RESTRICT)
    } else if temp <= TEMP_BOOST_MAX {
        ("BOOST", FCC_BOOST)
    } else if temp <= TEMP_FAST_MAX {
        ("FAST", FCC_FAST)
    } else if temp <= TEMP_BALANCED_MAX {
        ("BALANCED", FCC_BALANCED)
    } else if temp <= TEMP_WARM_MAX {
        ("WARM", FCC_WARM)
    } else {
        ("HOT_TAPER", FCC_HOT_TAPER)
    };

    if soc >= SOC_SLOW_LIMIT && thermal_fcc > FCC_TRICKLE {
        zone = "TRICKLE";
        thermal_fcc = FCC_TRICKLE;
    }

    let cp_now = matches!(session.mode, ChargerMode::ChargePump)
        || is_charge_pump_active(v_usb, i_max_now);

    let (target_fcc, active_mode) = if cp_now {
        (thermal_fcc, "CP_TURBO".to_string())
    } else {
        let eff_icl = match session.mode {
            ChargerMode::Pd => {
                if i_max_now > 500_000 {
                    i_max_now
                } else {
                    session.locked_icl
                }
            }
            _ => session.locked_icl,
        };
        let i_usb_ma = eff_icl / 1000;
        let charger_cap_fcc = ((v_usb_mv * i_usb_ma * 88) / (v_bat_mv * 100)) * 1000;
        (charger_cap_fcc.min(thermal_fcc), session.mode.label())
    };

    apply_fcc(target_fcc);

    if matches!(session.mode, ChargerMode::Qc(_)) && !cp_now {
        write_node(USB_PSY, "current_max", session.locked_icl);
    }

    Some(format!(
        "Mode={active_mode} | Zone={zone} | SOC={soc}% | Temp={temp}C | VBUS={v_usb_mv}mV | IBAT={i_bat_ma}mA | SetFCC={}mA",
        target_fcc / 1000
    ))
}
