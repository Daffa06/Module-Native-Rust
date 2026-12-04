use std::thread;
use std::time::Duration;

use crate::config::*;
use crate::sysfs::*;

pub enum ChargerMode {
    Pd(i64),
    Qc(String),
    Dcp(String),
    Pc(String),
}

impl ChargerMode {
    pub fn label(&self) -> String {
        match self {
            Self::Pd(v) => format!("PD({v})"),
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

pub fn detect_and_calibrate() -> Option<Session> {
    thread::sleep(Duration::from_secs(4));
    if read_num(USB_PSY, "online") != 1 {
        return None;
    }

    let pd_active = read_num(USB_PSY, "pd_active");
    let usb_type = read_str(USB_PSY, "real_type");
    let v_usb = read_num(USB_PSY, "voltage_now");
    let i_max = read_num(USB_PSY, "current_max");
    let i_pd = read_num(USB_PSY, "pd_current_max");
    let i_settled = read_num(USB_PSY, "input_current_settled");

    // 1. USB-C to C (PD Fixed / PPS) & Mi Turbo 33W
    if pd_active >= 1 || usb_type == "USB_PD" {
        let icl = [i_pd, i_max, 2_500_000].into_iter().find(|&v| v > 0).unwrap();
        let mode = ChargerMode::Pd(pd_active);
        log_event(&format!(
            "Detected {} ({usb_type}) | VBUS={}mV | Negotiated ICL={}mA",
            mode.label(), v_usb / 1000, icl / 1000
        ));
        return Some(Session { mode, locked_icl: icl });
    }

    // 2. USB-A to C Quick Charge (HVDCP)
    if usb_type.contains("HVDCP") {
        let mut cur_icl = [i_settled, i_max, 1_500_000]
            .into_iter()
            .find(|&v| v >= 1_000_000)
            .unwrap();

        apply_fcc(FCC_FAST);
        thread::sleep(Duration::from_secs(1));

        let v_base = read_num(USB_PSY, "voltage_now");
        if v_base >= 7_500_000 {
            while cur_icl < QC_MAX_ICL {
                let next = (cur_icl + QC_STEP_ICL).min(QC_MAX_ICL);
                write_node(USB_PSY, "current_max", next);
                thread::sleep(Duration::from_secs(2));

                if read_num(USB_PSY, "online") != 1 {
                    return None;
                }
                let drop = v_base - read_num(USB_PSY, "voltage_now");
                let limited = read_num(BAT_PSY, "input_current_limited") == 1;

                if drop > QC_VBUS_DROP_UV || limited {
                    cur_icl = (cur_icl - QC_STEP_ICL).max(1_500_000);
                    write_node(USB_PSY, "current_max", cur_icl);
                    break;
                }
                cur_icl = next;
            }
        }

        let mode = ChargerMode::Qc(usb_type);
        log_event(&format!(
            "Detected {} | BaseV={}mV | Locked ICL={}mA",
            mode.label(), v_base / 1000, cur_icl / 1000
        ));
        return Some(Session { mode, locked_icl: cur_icl });
    }

    // 3. Power adapter 5V (DCP / FLOAT)
    if usb_type == "USB_DCP" || usb_type == "USB_FLOAT" {
        let icl = if i_settled > 500_000 { i_settled.min(2_000_000) } else { 1_800_000 };
        let mode = ChargerMode::Dcp(usb_type);
        log_event(&format!(
            "Detected {} | VBUS={}mV | Safe ICL={}mA",
            mode.label(), v_usb / 1000, icl / 1000
        ));
        return Some(Session { mode, locked_icl: icl });
    }

    // 4. Port USB PC / Laptop (pass-through)
    let mode = ChargerMode::Pc(usb_type);
    log_event(&format!("Detected {} - Pass-through", mode.label()));
    Some(Session { mode, locked_icl: 0 })
}

pub fn update_charging(session: &Session, overheat_cnt: &mut u32) -> Option<String> {
    if session.locked_icl == 0 {
        return None;
    }

    let temp = read_battery_temp();
    let soc = read_num(BAT_PSY, "capacity");
    let v_usb = read_num(USB_PSY, "voltage_now");
    let v_bat = read_num(BAT_PSY, "voltage_now");

    let v_usb_mv = (if v_usb < 4_500_000 { 5_000_000 } else { v_usb }) / 1000;
    let v_bat_mv = (if v_bat < 3_200_000 { 4_000_000 } else { v_bat }) / 1000;
    let i_usb_ma = session.locked_icl / 1000;

    let eff = if matches!(session.mode, ChargerMode::Pd(2)) { 93 } else { 88 };
    let charger_cap_fcc = ((v_usb_mv * i_usb_ma * eff) / (v_bat_mv * 100)) * 1000;

    let (mut zone, mut thermal_fcc) = match temp {
        t if t >= TEMP_SAFE_MAX => {
            *overheat_cnt += 1;
            if *overheat_cnt >= 5 {
                log_event(&format!(
                    "EMERGENCY: Temp {t}C! Throttling FCC to {}mA.",
                    FCC_RESTRICT / 1000
                ));
                *overheat_cnt = 0;
            }
            ("OVERHEAT", FCC_RESTRICT)
        }
        t => {
            *overheat_cnt = 0;
            if t < TEMP_TOO_COLD { ("TOO_COLD", FCC_RESTRICT) }
            else if t < TEMP_SAFE_MIN { ("BOOST", FCC_BOOST) }
            else if t < TEMP_SAFE_WARM { ("FAST", FCC_FAST) }
            else { ("WARM", FCC_WARM) }
        }
    };

    if soc >= SOC_SLOW_LIMIT && thermal_fcc > FCC_TRICKLE {
        zone = "TRICKLE";
        thermal_fcc = FCC_TRICKLE;
    }

    let target_fcc = charger_cap_fcc.min(thermal_fcc);
    apply_fcc(target_fcc);

    if matches!(session.mode, ChargerMode::Qc(_)) {
        write_node(USB_PSY, "current_max", session.locked_icl);
    }

    let est_watt = (v_usb_mv * i_usb_ma) / 1_000_000;
    Some(format!(
        "Mode={} | Zone={zone} | SOC={soc}% | Temp={temp}C | VBUS={v_usb_mv}mV | Cap~{est_watt}W | FCC={}mA",
        session.mode.label(), target_fcc / 1000
    ))
}