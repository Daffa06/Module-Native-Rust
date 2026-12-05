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

// Mapping to charge_control_limit (0-16; low value = the current is getting big)
pub const LVL_BOOST: i64 = 3;
pub const LVL_FAST: i64 = 5;
pub const LVL_BALANCED: i64 = 6;
pub const LVL_WARM: i64 = 7;
pub const LVL_HOT_TAPER: i64 = 8;
pub const LVL_TRICKLE: i64 = 9;
pub const LVL_RESTRICT: i64 = 10;

// Parameter prevent PPS before reach zone stall 9.5V–9.95V (uV)
pub const VBUS_GUARD_UV: i64 = 9_050_000;
pub const VBUS_STALL_UV: i64 = 9_300_000;

// Safe limit ramp-up USB A-to-C (QC)
pub const QC_MAX_ICL: i64 = 2_800_000;
pub const QC_STEP_ICL: i64 = 150_000;
pub const QC_VBUS_DROP_UV: i64 = 400_000;

pub const SOC_SLOW_LIMIT: i64 = 80;

// Path sysfs
pub const USB_PSY: &str = "/sys/class/power_supply/usb";
pub const BAT_PSY: &str = "/sys/class/power_supply/battery";
