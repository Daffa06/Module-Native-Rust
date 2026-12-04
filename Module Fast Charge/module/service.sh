#!/system/bin/sh
MODDIR="${0%/*}"
BIN="$MODDIR/bin/qc_daemon"

# Check binary
 chmod 755 "$BIN" 2>/dev/null

# Kill service if already run
pkill -f "$BIN" 2>/dev/null

# Run daemon on background
if command -v nohup >/dev/null 2>&1; then
  nohup "$BIN" </dev/null >/dev/null 2>&1 &
else
  "$BIN" </dev/null >/dev/null 2>&1 &
fi
