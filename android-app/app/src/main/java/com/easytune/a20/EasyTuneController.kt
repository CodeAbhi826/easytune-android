package com.easytune.a20

import android.content.Context
import android.content.Intent
import android.media.audiofx.AudioEffect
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

    private const val BYPASS_FLAG_FILE = "/data/local/tmp/easytune.bypass"
    private const val DEV_BYPASS_FLAG_FILE = "/dev/easytune.bypass"

    private var audioEffectInstance: AudioEffect? = null

    /**
     * Checks if EasyTune DSP is currently enabled.
     * Combines saved preferences and presence of the bypass flag file.
     */
    fun isEasyTuneEnabled(context: Context): Boolean {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val prefEnabled = prefs.getBoolean(PREF_KEY_ENABLED, true)
        val bypassFile = File(BYPASS_FLAG_FILE)
        val devBypassFile = File(DEV_BYPASS_FLAG_FILE)
        if (bypassFile.exists() || devBypassFile.exists()) {
            return false
        }
        return prefEnabled
    }

    /**
     * Sets EasyTune enabled/disabled state using Dual-Path synchronization:
     * Path 1: AOSP AudioEffect UUID binder on audioSession = 0.
     * Path 2: Root shell creating/removing /data/local/tmp/easytune.bypass and /dev/easytune.bypass.
     */
    fun setEasyTuneEnabled(context: Context, enabled: Boolean) {
        // 1. Save state in SharedPreferences
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        prefs.edit().putBoolean(PREF_KEY_ENABLED, enabled).apply()

        // 2. Dual-Path: Root file flag & system property synchronization
        syncViaRoot(enabled)

        // 3. Dual-Path: AudioEffect API invocation
        syncViaAudioEffect(enabled)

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
                    "rm -f $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE 2>/dev/null; setprop persist.sys.easytune.enable 1"
                } else {
                    "touch $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE && chmod 666 $BYPASS_FLAG_FILE $DEV_BYPASS_FLAG_FILE; setprop persist.sys.easytune.enable 0"
                }
                val process = Runtime.getRuntime().exec(arrayOf("su", "-c", cmd))
                process.waitFor()
            } catch (e: Exception) {
                // If su fails or device is not rooted at runtime, fallback to direct File I/O
                try {
                    val file1 = File(BYPASS_FLAG_FILE)
                    val file2 = File(DEV_BYPASS_FLAG_FILE)
                    if (enabled) {
                        if (file1.exists()) file1.delete()
                        if (file2.exists()) file2.delete()
                    } else {
                        try { file1.createNewFile(); file1.setReadable(true, false) } catch (_: Exception) {}
                        try { file2.createNewFile(); file2.setReadable(true, false) } catch (_: Exception) {}
                    }
                } catch (ioe: Exception) {
                    Log.w(TAG, "Root and fallback flag file sync failed: ${ioe.message}")
                }
            }
        }.start()
    }

    private fun syncViaAudioEffect(enabled: Boolean) {
        try {
            if (audioEffectInstance == null) {
                val constructor = AudioEffect::class.java.getDeclaredConstructor(
                    UUID::class.java,
                    UUID::class.java,
                    Int::class.javaPrimitiveType,
                    Int::class.javaPrimitiveType
                )
                constructor.isAccessible = true
                audioEffectInstance = constructor.newInstance(EASYTUNE_TYPE_UUID, EASYTUNE_IMPL_UUID, 0, 0) as AudioEffect
            }
            audioEffectInstance?.let { fx ->
                fx.enabled = enabled
                val paramId = 0xEA57
                val paramVal = if (enabled) 1 else 0
                try {
                    val method = AudioEffect::class.java.getMethod(
                        "setParameter",
                        Int::class.javaPrimitiveType,
                        Int::class.javaPrimitiveType
                    )
                    method.invoke(fx, paramId, paramVal)
                } catch (e: Exception) {
                    Log.d(TAG, "setParameter note: ${e.message}")
                }
            }
        } catch (e: Throwable) {
            Log.d(TAG, "AudioEffect framework bind note (handled gracefully via HAL bypass): ${e.message}")
        }
    }
}
