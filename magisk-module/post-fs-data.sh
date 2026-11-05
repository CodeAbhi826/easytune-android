#!/system/bin/sh
# EasyTune Galaxy A20 post-fs-data initialization script
# Dynamically patches audio_effects.xml and audio_effects_sec.xml

MODDIR=${0%/*}

# Set SELinux context on native soundfx libraries
chmod 0644 $MODDIR/system/vendor/lib/soundfx/libeasytune_effect.so 2>/dev/null
chmod 0644 $MODDIR/system/vendor/lib64/soundfx/libeasytune_effect.so 2>/dev/null
chcon u:object_r:vendor_file:s0 $MODDIR/system/vendor/lib/soundfx/libeasytune_effect.so 2>/dev/null
chcon u:object_r:vendor_file:s0 $MODDIR/system/vendor/lib64/soundfx/libeasytune_effect.so 2>/dev/null

mkdir -p $MODDIR/system/vendor/etc

# Patch an audio effects XML configuration file
patch_xml() {
    local SRC="$1"
    local DEST="$2"

    [ ! -f "$SRC" ] && return

    # Skip if already patched
    if grep -q "libeasytune_effect.so" "$SRC"; then
        return
    fi

    # Copy base configuration
    cp -f "$SRC" "$DEST"

    # Inject library definition
    if grep -q "<libraries>" "$DEST"; then
        sed -i '/<libraries>/a \        <library name="easytune" path="libeasytune_effect.so"/>' "$DEST"
    fi

    # Inject effect definition
    if grep -q "<effects>" "$DEST"; then
        sed -i '/<effects>/a \        <effect name="easytune" library="easytune" uuid="f4a5c8d0-7e2b-49b1-9c6a-82d3e1b0a205"/>' "$DEST"
    fi

    # Inject stream postprocessing hook into music, movie, and voice_call streams
    for st in music movie voice_call; do
        if grep -q "<stream type=\"$st\">" "$DEST"; then
            sed -i "/<stream type=\"$st\">/a \\            <apply effect=\"easytune\"/>" "$DEST"
        elif grep -q "<postprocess>" "$DEST"; then
            sed -i "/<postprocess>/a \\        <stream type=\"$st\">\\n            <apply effect=\"easytune\"/>\\n        </stream>" "$DEST"
        fi
    done

    chmod 0644 "$DEST"
    chcon u:object_r:vendor_configs_file:s0 "$DEST"
}

# On Samsung devices, audio_effects_sec.xml takes precedence. Never patch multiple XML files simultaneously
# to avoid duplicate UUID registration causing EffectsFactory to place easytune into Skipped effects.
if [ -f /vendor/etc/audio_effects_sec.xml ]; then
    patch_xml /vendor/etc/audio_effects_sec.xml $MODDIR/system/vendor/etc/audio_effects_sec.xml
elif [ -f /vendor/etc/audio_effects.xml ]; then
    patch_xml /vendor/etc/audio_effects.xml $MODDIR/system/vendor/etc/audio_effects.xml
elif [ -f /system/etc/audio_effects.xml ]; then
    mkdir -p $MODDIR/system/etc
    patch_xml /system/etc/audio_effects.xml $MODDIR/system/etc/audio_effects.xml
fi
