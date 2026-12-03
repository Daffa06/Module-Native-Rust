#!/system/bin/sh
#
# FastCharge Manager v2 - Voltage & Current Controlled
#
#

LOG_FILE="/sdcard/QuickCharge_manager.log"
LOG_MAX_LINES=50
LOG_INTERVAL=60
CONTROL_INTERVAL=2

# Global Variables
last_log_ts=0
overheat_counter=0
stuck_counter=0
last_zone=""

# --- CONFIG JEITA (Suhu) ---
TEMP_TOO_COLD=15
TEMP_SAFE_MIN=38
TEMP_SAFE_WARM=42
TEMP_SAFE_MAX=45

# --- CONFIG TEGANGAN & ARUS (MICRO UNIT) ---
# Max Boost (Target ~30W+)
VOLT_BOOST=12000000
CURR_BOOST=6500000

# Fast (Target ~22W - 27W)
VOLT_FAST=9000000
CURR_FAST=5500000

# Warm (Target ~15W - 18W)
VOLT_WARM=9000000
CURR_WARM=4000000

# 5V/2A = 10W (Restrict / Overheat Protection)
VOLT_RESTRICT=5000000
CURR_RESTRICT=2000000

# --- CONFIG SOC (Kapasitas Baterai) ---
SOC_SLOW_LIMIT=80

# --- SYSFS NODES ---
NODE_USB="/sys/class/power_supply/usb"
NODE_USB_ONLINE="$NODE_USB/online"
NODE_BATTERY_TEMP="/sys/class/power_supply/battery/temp"
NODE_CAPACITY="/sys/class/power_supply/battery/capacity"

OVERRIDE_CURRENT_NODES="
/sys/class/power_supply/usb/current_max
/sys/class/power_supply/usb/hw_current_max
/sys/class/power_supply/usb/pd_current_max
/sys/class/power_supply/usb/ctm_current_max
/sys/class/power_supply/main/current_max
/sys/class/power_supply/main/constant_charge_current_max
/sys/class/power_supply/battery/current_max
/sys/class/power_supply/battery/constant_charge_current_max
/sys/class/qcom-battery/restricted_current
"

OVERRIDE_VOLTAGE_NODES="
/sys/class/power_supply/usb/voltage_max
/sys/class/power_supply/usb/pd_voltage_max
/sys/class/power_supply/main/voltage_max
/sys/class/power_supply/battery/voltage_max
/sys/class/power_supply/battery/constant_charge_voltage_max
/sys/class/power_supply/main/constant_charge_voltage_max
"

chmod -R 777 /sys/class/power_supply/*/* 2>/dev/null
chmod -R 777 /sys/module/qpnp_smbcharger/*/* 2>/dev/null

# ==========================================
#           HELPER FUNCTIONS
# ==========================================

log_event() {
  [ -f "$LOG_FILE" ] && lines=$(wc -l "$LOG_FILE" | awk '{print $1}') || lines=0
  if [ "$lines" -ge "$LOG_MAX_LINES" ]; then echo "Log reset" > "$LOG_FILE"; fi
  echo "[$(date '+%Y-%m-%d %H:%M:%S')] $*" >> "$LOG_FILE"
}

log_status() {
  now_ts=$(date +%s)
  if [ $((now_ts - last_log_ts)) -ge $LOG_INTERVAL ]; then
    last_log_ts=$now_ts
    log_event "$*"
  fi
}

get_fmt_voltage() {
  local raw=$1
  local int=$((raw / 1000000))
  local dec=$(( (raw % 1000000) / 10000 ))
  if [ "$dec" -lt 10 ]; then dec="0$dec"; fi
  echo "${int}.${dec}V"
}

read_battery_temp() {
  if [ -e "$NODE_BATTERY_TEMP" ]; then
    raw=$(cat "$NODE_BATTERY_TEMP" 2>/dev/null || echo 0)
    if [ "$raw" -ge 100000 ]; then echo $((raw / 1000));
    elif [ "$raw" -ge 100 ]; then echo $((raw / 10));
    else echo "$raw"; fi
  else echo 0; fi
}

disable_stock_limiters() {
  echo 0 > /sys/class/power_supply/battery/step_charging_enabled 2>/dev/null
  echo 0 > /sys/class/power_supply/battery/step_charging_use_jeita 2>/dev/null
  echo 0 > /sys/class/power_supply/battery/system_temp_level 2>/dev/null
}

zone_tag_for_temp() {
  t=$1
  if [ "$t" -lt "$TEMP_TOO_COLD" ]; then echo "ZONE=TOO_COLD"
  elif [ "$t" -lt "$TEMP_SAFE_MIN" ]; then echo "ZONE=BOOST"
  elif [ "$t" -lt "$TEMP_SAFE_WARM" ]; then echo "ZONE=FAST"
  elif [ "$t" -lt "$TEMP_SAFE_MAX" ]; then echo "ZONE=WARM"
  else echo "ZONE=RESTRICT"; fi
}

apply_power_limits() {
  local target_v=$1
  local target_c=$2
  for node in $OVERRIDE_VOLTAGE_NODES; do
    [ -e "$node" ] && echo "$target_v" > "$node" 2>/dev/null
  done

  for node in $OVERRIDE_CURRENT_NODES; do
    [ -e "$node" ] && echo "$target_c" > "$node" 2>/dev/null
  done

  [ -e "/sys/class/power_supply/pc_port/current_max" ] && echo "$PC_PORT_LIMIT" > /sys/class/power_supply/pc_port/current_max 2>/dev/null
}

# ==========================================
#           LOGIC FUNCTIONS
# ==========================================

calculate_and_apply_power() {
  local temp=$1
  local soc=$2
  local target_v=$VOLT_RESTRICT
  local target_c=$CURR_RESTRICT
  local zone="RESTRICT"

  if [ "$temp" -ge "$TEMP_SAFE_MAX" ]; then
    zone="OVERHEAT"
    target_v=$VOLT_RESTRICT
    target_c=$CURR_RESTRICT
    overheat_counter=$((overheat_counter + 1))

    if [ "$overheat_counter" -ge 5 ]; then
      log_event "EMERGENCY: Temp $temp°C! Restricting to 5V/2A."
      apply_power_limits "$target_v" "$target_c"
      sleep 5
      overheat_counter=0
      return
    fi
  else
    overheat_counter=0

    if [ "$temp" -lt "$TEMP_TOO_COLD" ]; then
      zone="TOO_COLD"
      target_v=$VOLT_RESTRICT
      target_c=$CURR_RESTRICT
    elif [ "$temp" -lt "$TEMP_SAFE_MIN" ]; then
      zone="BOOST (33W)"
      target_v=$VOLT_BOOST
      target_c=$CURR_BOOST
    elif [ "$temp" -lt "$TEMP_SAFE_WARM" ]; then
      zone="FAST (27W)"
      target_v=$VOLT_FAST
      target_c=$CURR_FAST
    else
      zone="WARM (~20W)"
      target_v=$VOLT_WARM
      target_c=$CURR_WARM
    fi
  fi

  if [ "$soc" -ge "$SOC_SLOW_LIMIT" ]; then
    zone="TRICKLE_CHARGE"
    target_v=$VOLT_RESTRICT
    target_c=$CURR_RESTRICT
  fi

  apply_power_limits "$target_v" "$target_c"
  log_status "SOC=${soc}% | Temp=${temp}°C | Mode=${zone} | Req: $((target_v/1000000))V / $((target_c/1000000))A"
}

# ==========================================
#           MAIN LOOP
# ==========================================

main_loop() {
  log_event "FastCharge Manager Started"
  renice -n -15 $$ 2>/dev/null
  disable_stock_limiters

while true; do
    online=$(cat "$NODE_USB_ONLINE" 2>/dev/null || echo 0)
    if [ "$online" = "1" ]; then
      batt_temp=$(read_battery_temp)
      batt_soc=$(cat "$NODE_CAPACITY" 2>/dev/null || echo 0)
      calculate_and_apply_power "$batt_temp" "$batt_soc"
    else
      overheat_counter=0
    fi
    sleep "$CONTROL_INTERVAL"
  done
}

[ "$(id -u)" -ne 0 ] && { echo "Must run as root"; exit 1; }
main_loop
