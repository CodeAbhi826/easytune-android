#!/system/bin/sh
# EasyTune post-fs-data initialization script
# Dynamically patches audio_effects.xml and audio_effects_sec.xml
# Supports chaining onto existing active audio / Dual-Speaker Magisk modules

MODDIR=${0%/*}

# Set SELinux context on native soundfx libraries
chmod 0644 $MODDIR/system/vendor/lib/soundfx/libeasytune_effect.so 2>/dev/null
chmod 0644 $MODDIR/system/vendor/lib64/soundfx/libeasytune_effect.so 2>/dev/null
chcon u:object_r:vendor_file:s0 $MODDIR/system/vendor/lib/soundfx/libeasytune_effect.so 2>/dev/null
chcon u:object_r:vendor_file:s0 $MODDIR/system/vendor/lib64/soundfx/libeasytune_effect.so 2>/dev/null

mkdir -p $MODDIR/system/vendor/etc

# Find base configuration:
# 1. Scans /data/adb/modules/* for any active audio/dual-speaker module's audio_effects[_sec].xml
# 2. Skips easytune's own module directory and disabled/removed modules
# 3. Falls back to stock /vendor/etc or /system/etc
find_base_xml() {
    # Scan active Magisk modules for vendor audio_effects_sec.xml
    for mod in /data/adb/modules/*; do
        [ ! -d "$mod" ] && continue
        case "$mod" in
            *easytune*) continue ;;
        esac
        [ -f "$mod/disable" ] && continue
        [ -f "$mod/remove" ] && continue

        if [ -f "$mod/system/vendor/etc/audio_effects_sec.xml" ]; then
            echo "$mod/system/vendor/etc/audio_effects_sec.xml"
            return
        elif [ -f "$mod/system/vendor/etc/audio_effects.xml" ]; then
            echo "$mod/system/vendor/etc/audio_effects.xml"
            return
        elif [ -f "$mod/system/etc/audio_effects_sec.xml" ]; then
            echo "$mod/system/etc/audio_effects_sec.xml"
            return
        elif [ -f "$mod/system/etc/audio_effects.xml" ]; then
            echo "$mod/system/etc/audio_effects.xml"
            return
        fi
    done

    # Fallback to stock system/vendor files
    if [ -f /vendor/etc/audio_effects_sec.xml ]; then
        echo "/vendor/etc/audio_effects_sec.xml"
    elif [ -f /vendor/etc/audio_effects.xml ]; then
        echo "/vendor/etc/audio_effects.xml"
    elif [ -f /system/etc/audio_effects_sec.xml ]; then
        echo "/system/etc/audio_effects_sec.xml"
    elif [ -f /system/etc/audio_effects.xml ]; then
        echo "/system/etc/audio_effects.xml"
    fi
}

# Patch an audio effects XML configuration file
patch_xml() {
    local SRC="$1"
    local DEST="$2"

    [ -z "$SRC" ] || [ ! -f "$SRC" ] && return

    # If already patched in source, ensure copied to destination with proper permissions
    if grep -q "libeasytune_effect.so" "$SRC"; then
        cp -f "$SRC" "$DEST"
        chmod 0644 "$DEST"
        chcon u:object_r:vendor_configs_file:s0 "$DEST" 2>/dev/null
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

    # Ensure postprocess section exists
    if ! grep -q "<postprocess>" "$DEST"; then
        if grep -q "</audio_effects_conf>" "$DEST"; then
            sed -i 's|</audio_effects_conf>|    <postprocess>\n    </postprocess>\n</audio_effects_conf>|' "$DEST"
        fi
    fi

    # Inject stream postprocessing hook ONLY into music and movie (never voice_call)
    for st in music movie; do
        if grep -q "<stream type=\"$st\">" "$DEST"; then
            sed -i "/<stream type=\"$st\">/a \\            <apply effect=\"easytune\"/>" "$DEST"
        elif grep -q "<postprocess>" "$DEST"; then
            sed -i "/<postprocess>/a \\        <stream type=\"$st\">\\n            <apply effect=\"easytune\"/>\\n        </stream>" "$DEST"
        fi
    done

    chmod 0644 "$DEST"
    chcon u:object_r:vendor_configs_file:s0 "$DEST"
}

BASE_XML=$(find_base_xml)

if [ -n "$BASE_XML" ]; then
    case "$BASE_XML" in
        *audio_effects_sec.xml)
            patch_xml "$BASE_XML" "$MODDIR/system/vendor/etc/audio_effects_sec.xml"
            ;;
        *system/etc/audio_effects*)
            mkdir -p "$MODDIR/system/etc"
            patch_xml "$BASE_XML" "$MODDIR/system/etc/audio_effects.xml"
            ;;
        *)
            patch_xml "$BASE_XML" "$MODDIR/system/vendor/etc/audio_effects.xml"
            ;;
    esac
fi
