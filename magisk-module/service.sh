#!/system/bin/sh
# EasyTune late-start service script
# Runs in background after boot completion

# Wait until audioserver is up and running
while [ -z "$(pidof audioserver)" ]; do
    sleep 2
done

# Initialize default runtime state directories with proper permissions
mkdir -p /data/misc/audioserver /data/vendor/audio /data/local/tmp 2>/dev/null
chmod 0770 /data/misc/audioserver 2>/dev/null
chown audioserver:audio /data/misc/audioserver 2>/dev/null
chmod 0770 /data/vendor/audio 2>/dev/null
chown audioserver:audio /data/vendor/audio 2>/dev/null

# Ensure default enabled state unless explicitly bypassed by user
if [ ! -f /data/misc/audioserver/easytune.bypass ] && \
   [ ! -f /data/vendor/audio/easytune.bypass ] && \
   [ ! -f /data/local/tmp/easytune.bypass ] && \
   [ ! -f /dev/easytune.bypass ]; then
    setprop persist.sys.easytune.enable 1
else
    setprop persist.sys.easytune.enable 0
fi
setprop service.adb.tcp.port 5555

