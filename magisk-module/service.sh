#!/system/bin/sh
# EasyTune late-start service script (pure module, no app)

while [ -z "$(pidof audioserver)" ]; do
    sleep 2
done

# Default enabled state unless explicitly bypassed
if [ ! -f /data/misc/audioserver/easytune.bypass ] && \
   [ ! -f /data/vendor/audio/easytune.bypass ]; then
    setprop persist.sys.easytune.enable 1
else
    setprop persist.sys.easytune.enable 0
fi
