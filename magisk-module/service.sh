#!/system/bin/sh
# EasyTune Galaxy A20 late-start service script
# Runs in background after boot completion

# Wait until audioserver is up and running
while [ -z "$(pidof audioserver)" ]; do
    sleep 2
done

# Initialize default runtime state directory and flags
mkdir -p /data/local/tmp
chmod 1777 /data/local/tmp

# Ensure default enabled state unless explicitly bypassed by user
if [ ! -f /data/local/tmp/easytune.bypass ] && [ ! -f /dev/easytune.bypass ]; then
    setprop persist.sys.easytune.enable 1
else
    setprop persist.sys.easytune.enable 0
fi
