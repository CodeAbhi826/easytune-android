package com.easytune.a20

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.media.audiofx.AudioEffect
import android.os.Build
import android.util.Log

/**
 * BroadcastReceiver for media player session open/close events:
 * - AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION
 * - AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION
 *
 * Ensures audio sessions opened by media players (Spotify, YouTube, Samsung Music, etc.)
 * are forwarded to EasyTuneService even when the UI is not in the foreground.
 */
class AudioSessionReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent?) {
        if (intent == null) return
        val action = intent.action ?: return
        val sessionId = intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION, AudioEffect.ERROR_BAD_VALUE)
        val packageName = intent.getStringExtra(AudioEffect.EXTRA_PACKAGE_NAME) ?: "unknown"

        Log.d(TAG, "AudioSessionReceiver: action=$action, session=$sessionId, pkg=$packageName")

        val service = EasyTuneService.instance
        if (service != null) {
            when (action) {
                AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION -> service.onSessionOpen(sessionId, packageName)
                AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION -> service.onSessionClose(sessionId, packageName)
            }
        } else {
            // Service not running yet, wake it up and pass the session intent
            val serviceIntent = Intent(context, EasyTuneService::class.java).apply {
                this.action = action
                putExtras(intent)
            }
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(serviceIntent)
                } else {
                    context.startService(serviceIntent)
                }
            } catch (t: Throwable) {
                Log.e(TAG, "Failed to forward session intent to EasyTuneService: ${t.message}", t)
            }
        }
    }

    companion object {
        private const val TAG = "AudioSessionReceiver"
    }
}
