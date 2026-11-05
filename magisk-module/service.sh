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

# Relax hidden API restrictions for companion app reflection
settings put global hidden_api_policy 1 2>/dev/null || true
settings put global hidden_api_policy_p_apps 1 2>/dev/null || true
settings put global hidden_api_policy_pre_p_apps 1 2>/dev/null || true

# Fallback: ensure Earphone Volume is initialized to 9 for top earpiece speaker playback
if command -v tinymix >/dev/null 2>&1; then
    tinymix "Earphone Volume" 9 2>/dev/null || true
elif [ -x /data/local/tmp/tinymix ]; then
    /data/local/tmp/tinymix "Earphone Volume" 9 2>/dev/null || true
elif [ -x /system/bin/tinymix ]; then
    /system/bin/tinymix "Earphone Volume" 9 2>/dev/null || true
elif [ -x /vendor/bin/tinymix ]; then
    /vendor/bin/tinymix "Earphone Volume" 9 2>/dev/null || true
else
    tinymix "Earphone Volume" 9 2>/dev/null || true
fi


