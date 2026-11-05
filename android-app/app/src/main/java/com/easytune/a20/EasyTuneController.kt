package com.easytune.a20

import android.content.Context
import android.content.Intent
import android.util.Log
import java.io.File
import java.util.UUID

object EasyTuneController {
    private const val TAG = "EasyTuneController"
    const val PREFS_NAME = "easytune_prefs"
    const val PREF_KEY_ENABLED = "easytune_enabled"
    const val ACTION_STATE_CHANGED = "com.easytune.a20.ACTION_STATE_CHANGED"
    const val EXTRA_ENABLED = "enabled"

    // AOSP AudioEffect UUIDs
    // Type UUID: ec7178ec-e5e1-4432-a3f4-4657e6795210
    val EASYTUNE_TYPE_UUID: UUID = UUID.fromString("ec7178ec-e5e1-4432-a3f4-4657e6795210")
    // Implementation UUID: f4a5c8d0-7e2b-49b1-9c6a-82d3e1b0a205
    val EASYTUNE_IMPL_UUID: UUID = UUID.fromString("f4a5c8d0-7e2b-49b1-9c6a-82d3e1b0a205")
    const val EASYTUNE_PARAM_BYPASS: Int = 0xEA57

    private const val AUDIOSERVER_BYPASS_FILE = "/data/misc/audioserver/easytune.bypass"
    private const val VENDOR_AUDIO_BYPASS_FILE = "/data/vendor/audio/easytune.bypass"
    private const val BYPASS_FLAG_FILE = "/data/local/tmp/easytune.bypass"
    private const val DEV_BYPASS_FLAG_FILE = "/dev/easytune.bypass"

    /**
     * Checks if EasyTune DSP is currently enabled.
     * Combines saved preferences, system property persist.sys.easytune.enable,
     * and presence of bypass flag files.
     */
    fun isEasyTuneEnabled(context: Context): Boolean {
        val audioserverBypass = File(AUDIOSERVER_BYPASS_FILE)
        val vendorBypass = File(VENDOR_AUDIO_BYPASS_FILE)
        val bypassFile = File(BYPASS_FLAG_FILE)
        val devBypassFile = File(DEV_BYPASS_FLAG_FILE)
        if (audioserverBypass.exists() || vendorBypass.exists() || bypassFile.exists() || devBypassFile.exists()) {
            return false
        }

        val prop = getSystemProperty("persist.sys.easytune.enable", "")
        if (prop == "0") {
            return false
        } else if (prop == "1") {
            return true
        }

        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return prefs.getBoolean(PREF_KEY_ENABLED, true)
    }

    /**
     * Reads an Android system property via reflection on android.os.SystemProperties.
     */
    fun getSystemProperty(key: String, def: String = ""): String {
        return try {
            val clazz = Class.forName("android.os.SystemProperties")
            val getMethod = clazz.getMethod("get", String::class.java, String::class.java)
            getMethod.invoke(null, key, def) as String
        } catch (_: Throwable) {
            def
        }
    }

    /**
     * Sets EasyTune enabled/disabled state using Triple-Path synchronization:
     * Path 1: Persistent EasyTuneService synchronizing session 0 and active media sessions.
     * Path 2: Root shell updating persist.sys.easytune.enable and creating/removing SELinux-safe bypass files.
     * Path 3: Direct application state notification.
     */
    fun setEasyTuneEnabled(context: Context, enabled: Boolean) {
        // 1. Save state in SharedPreferences
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        prefs.edit().putBoolean(PREF_KEY_ENABLED, enabled).apply()

        // 2. Triple-Path: Root file flag & system property synchronization
        syncViaRoot(enabled)

        // 3. Triple-Path: Persistent foreground service & AudioEffect session sync
        EasyTuneService.syncState(context, enabled)

        // 4. Notify app components and Quick Settings tile
        val intent = Intent(ACTION_STATE_CHANGED).apply {
            putExtra(EXTRA_ENABLED, enabled)
            setPackage(context.packageName)
        }
        context.sendBroadcast(intent)
        Log.i(TAG, "EasyTune state updated: enabled=$enabled")
    }

    /**
     * Toggles EasyTune state and returns the new enabled state.
     */
    fun toggle(context: Context): Boolean {
        val currentState = isEasyTuneEnabled(context)
        val newState = !currentState
        setEasyTuneEnabled(context, newState)
        return newState
    }

    /**
     * Re-applies the saved state (used by BootReceiver).
     */
    fun applyState(context: Context) {
        val enabled = isEasyTuneEnabled(context)
        setEasyTuneEnabled(context, enabled)
    }

    private fun syncViaRoot(enabled: Boolean) {
        Thread {
            try {
                val cmd = if (enabled) {
                    "rm -f $AUDIOSERVER_BYPASS_FILE $VENDOR_AUDIO_BYPASS_FILE $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE 2>/dev/null; setprop persist.sys.easytune.enable 1"
                } else {
                    "mkdir -p /data/misc/audioserver /data/vendor/audio 2>/dev/null; " +
                    "touch $AUDIOSERVER_BYPASS_FILE $VENDOR_AUDIO_BYPASS_FILE $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE 2>/dev/null; " +
                    "chmod 666 $AUDIOSERVER_BYPASS_FILE $VENDOR_AUDIO_BYPASS_FILE $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE 2>/dev/null; " +
                    "setprop persist.sys.easytune.enable 0"
                }
                val process = Runtime.getRuntime().exec(arrayOf("su", "-c", cmd))
                process.waitFor()
            } catch (e: Exception) {
                // If su fails or device is not rooted at runtime, fallback to direct File I/O
                try {
                    val files = listOf(
                        File(AUDIOSERVER_BYPASS_FILE),
                        File(VENDOR_AUDIO_BYPASS_FILE),
                        File(BYPASS_FLAG_FILE),
                        File(DEV_BYPASS_FLAG_FILE)
                    )
                    if (enabled) {
                        files.forEach { if (it.exists()) it.delete() }
                    } else {
                        files.forEach {
                            try { it.parentFile?.mkdirs(); it.createNewFile(); it.setReadable(true, false) } catch (_: Exception) {}
                        }
                    }
                } catch (ioe: Exception) {
                    Log.w(TAG, "Root and fallback flag file sync failed: ${ioe.message}")
                }
            }
        }.start()
    }
}
