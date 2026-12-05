pub const LOG_FILE: &str = "/sdcard/QuickCharge_manager.log";
pub const LOG_MAX_LINES: usize = 80;
pub const LOG_INTERVAL_SECS: u64 = 60;

// Temp limit JEITA (°C)
pub const TEMP_TOO_COLD: i64 = 15;
pub const TEMP_BOOST_MAX: i64 = 39;
pub const TEMP_FAST_MAX: i64 = 41;
pub const TEMP_BALANCED_MAX: i64 = 42;
pub const TEMP_WARM_MAX: i64 = 43;
pub const TEMP_OVERHEAT: i64 = 46;
pub const TEMP_RECOVER: i64 = 43;

// Temp limit Batt / FCC (uA)
pub const FCC_BOOST: i64 = 5_500_000;
pub const FCC_FAST: i64 = 4_500_000;
pub const FCC_BALANCED: i64 = 3_600_000;
pub const FCC_WARM: i64 = 3_000_000;
pub const FCC_HOT_TAPER: i64 = 2_200_000;
pub const FCC_RESTRICT: i64 = 1_500_000;
pub const FCC_TRICKLE: i64 = 1_800_000;

// Parameter Closed-Loop Auto-Scaling all adapter power C-to-C PD/PPS
pub const PD_CP_START_FCC: i64 = 2_800_000;
pub const PD_CP_STEP_FCC: i64 = 300_000;
pub const PD_CP_TRACK_MARGIN: i64 = 550_000;
pub const PD_CP_HEADROOM_SAFE_UV: i64 = 2_000_000;
pub const PD_CP_HEADROOM_MAX_UV: i64 = 2_200_000;

// Safe limit ramp-up USB A-to-C (QC)
pub const QC_MAX_ICL: i64 = 2_800_000;
pub const QC_STEP_ICL: i64 = 150_000;
pub const QC_VBUS_DROP_UV: i64 = 400_000;

pub const SOC_SLOW_LIMIT: i64 = 80;

// Path sysfs
pub const USB_PSY: &str = "/sys/class/power_supply/usb";
pub const BAT_PSY: &str = "/sys/class/power_supply/battery";

pub const FCC_NODES: &[&str] = &[
    "/sys/class/power_supply/battery/constant_charge_current_max",
    "/sys/class/power_supply/main/constant_charge_current_max",
    "/sys/class/qcom-battery/restricted_current",
    "/sys/class/power_supply/bq2597x-standalone/constant_charge_current_max",
];