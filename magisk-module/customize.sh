SKIPUNZIP=0

ui_print "***************************************************"
ui_print "       EasyTune Native Speaker Audio Engine        "
ui_print "***************************************************"

# Verify device architecture
if [ "$ARCH" != "arm64" ] && [ "$ARCH" != "arm" ]; then
    ui_print "! Unsupported architecture: $ARCH"
    abort "! Only ARM / ARM64 architectures are supported."
fi

ui_print "- Installing dual-ABI soundfx native DSP engines..."
set_perm_recursive $MODPATH/system/vendor/lib 0 0 0755 0644
set_perm_recursive $MODPATH/system/vendor/lib64 0 0 0755 0644
chcon -R u:object_r:vendor_file:s0 $MODPATH/system/vendor/lib/soundfx/
chcon -R u:object_r:vendor_file:s0 $MODPATH/system/vendor/lib64/soundfx/

ui_print "- Configuring SELinux contexts and permissions..."
set_perm $MODPATH/post-fs-data.sh 0 0 0755
set_perm $MODPATH/service.sh 0 0 0755

ui_print "- Pre-patching audio_effects & mixer_gains for overlayfs..."
sh "$MODPATH/post-fs-data.sh"

ui_print "- EasyTune installed successfully."
