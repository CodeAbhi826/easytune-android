package com.easytune.a20

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.media.audiofx.AudioEffect
import android.os.Build
import android.os.IBinder
import android.util.Log
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * 24/7 Persistent Background Audio Service for EasyTune.
 *
 * Implements the architecture of Viper4Android / JamesDSP:
 * 1. Runs as a persistent foreground service with low-priority notification.
 * 2. Maintains the permanent global AudioEffect instance on session 0 in memory.
 * 3. Listens to media player audio sessions (OPEN_AUDIO_EFFECT_CONTROL_SESSION and
 *    CLOSE_AUDIO_EFFECT_CONTROL_SESSION) and attaches per-session AudioEffect instances.
 * 4. Synchronizes enabled state across session 0 and all active media sessions.
 */
class EasyTuneService : Service() {

    private var globalEffect: AudioEffect? = null
    private val sessionEffects = ConcurrentHashMap<Int, AudioEffect>()

    private val sessionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent == null) return
            val action = intent.action ?: return
            val sessionId = intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION, AudioEffect.ERROR_BAD_VALUE)
            val packageName = intent.getStringExtra(AudioEffect.EXTRA_PACKAGE_NAME) ?: "unknown"
            when (action) {
                AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION -> {
                    onSessionOpen(sessionId, packageName)
                }
                AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION -> {
                    onSessionClose(sessionId, packageName)
                }
            }
        }
    }

    private val stateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val enabled = intent?.getBooleanExtra(
                EasyTuneController.EXTRA_ENABLED,
                EasyTuneController.isEasyTuneEnabled(this@EasyTuneService)
            ) ?: EasyTuneController.isEasyTuneEnabled(this@EasyTuneService)
            updateEffectsEnabled(enabled)
        }
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        Log.i(TAG, "Creating EasyTuneService...")

        createNotificationChannel()
        val isEnabled = EasyTuneController.isEasyTuneEnabled(this)
        startForegroundWithNotification(isEnabled)

        // Register session receiver for third-party media players
        val sessionFilter = IntentFilter().apply {
            addAction(AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION)
            addAction(AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(sessionReceiver, sessionFilter, Context.RECEIVER_EXPORTED)
        } else {
            registerReceiver(sessionReceiver, sessionFilter)
        }

        // Register state receiver for internal state updates
        val stateFilter = IntentFilter(EasyTuneController.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(stateReceiver, stateFilter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(stateReceiver, stateFilter)
        }

        // Initialize global effect on session 0
        initGlobalEffect(isEnabled)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val isEnabled = EasyTuneController.isEasyTuneEnabled(this)
        startForegroundWithNotification(isEnabled)

        val action = intent?.action
        Log.d(TAG, "onStartCommand received action: $action")
        when (action) {
            ACTION_SYNC_STATE -> {
                val state = intent.getBooleanExtra(EasyTuneController.EXTRA_ENABLED, isEnabled)
                updateEffectsEnabled(state)
            }
            AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION -> {
                val sessionId = intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION, AudioEffect.ERROR_BAD_VALUE)
                val packageName = intent.getStringExtra(AudioEffect.EXTRA_PACKAGE_NAME) ?: "unknown"
                onSessionOpen(sessionId, packageName)
            }
            AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION -> {
                val sessionId = intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION, AudioEffect.ERROR_BAD_VALUE)
                val packageName = intent.getStringExtra(AudioEffect.EXTRA_PACKAGE_NAME) ?: "unknown"
                onSessionClose(sessionId, packageName)
            }
            else -> {
                if (globalEffect == null) {
                    initGlobalEffect(isEnabled)
                } else {
                    updateEffectsEnabled(isEnabled)
                }
            }
        }

        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        Log.i(TAG, "Destroying EasyTuneService...")
        try {
            unregisterReceiver(sessionReceiver)
        } catch (_: Exception) {}
        try {
            unregisterReceiver(stateReceiver)
        } catch (_: Exception) {}

        // Release all active session effects
        for ((sid, fx) in sessionEffects) {
            try {
                fx.enabled = false
                fx.release()
                Log.d(TAG, "Released session $sid effect on destroy")
            } catch (_: Throwable) {}
        }
        sessionEffects.clear()

        // Release global effect
        try {
            globalEffect?.enabled = false
            globalEffect?.release()
            Log.d(TAG, "Released global effect on destroy")
        } catch (_: Throwable) {}
        globalEffect = null

        instance = null
        super.onDestroy()
    }

    private fun startForegroundWithNotification(enabled: Boolean) {
        val notification = buildNotification(enabled)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "EasyTune Service",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Keeps EasyTune acoustic engine active in background"
                setShowBadge(false)
                enableLights(false)
                enableVibration(false)
                setSound(null, null)
            }
            val nm = getSystemService(NotificationManager::class.java)
            nm?.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(enabled: Boolean): Notification {
        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val pendingIntent = PendingIntent.getActivity(this, 0, launchIntent, flags)

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        builder.setSmallIcon(android.R.drawable.ic_lock_power_off)
            .setContentTitle(if (enabled) "EasyTune Active" else "EasyTune Bypassed")
            .setContentText(if (enabled) "Speaker Acoustic Engine Running" else "DSP Engine Inactive")
            .setContentIntent(pendingIntent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            builder.setCategory(Notification.CATEGORY_SERVICE)
        }
        @Suppress("DEPRECATION")
        builder.setPriority(Notification.PRIORITY_LOW)

        return builder.build()
    }

    private fun initGlobalEffect(enabled: Boolean = EasyTuneController.isEasyTuneEnabled(this)) {
        try {
            if (globalEffect == null) {
                globalEffect = createAudioEffect(0)
            }
            globalEffect?.let { fx ->
                fx.enabled = enabled
                setBypassParameter(fx, enabled)
                Log.i(TAG, "Global AudioEffect(0) active (Effect ID: ${fx.id}, enabled=$enabled)")
            }
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to initialize global AudioEffect(0): ${t.message}", t)
        }
    }

    fun onSessionOpen(sessionId: Int, packageName: String?) {
        if (sessionId <= 0 || sessionId == AudioEffect.ERROR_BAD_VALUE) {
            return
        }
        if (sessionEffects.containsKey(sessionId)) {
            Log.d(TAG, "Session $sessionId already tracked")
            return
        }

        val enabled = EasyTuneController.isEasyTuneEnabled(this)
        val effect = createAudioEffect(sessionId)
        if (effect != null) {
            try {
                effect.enabled = enabled
                setBypassParameter(effect, enabled)
                sessionEffects[sessionId] = effect
                Log.i(TAG, "Hooked audio session $sessionId for $packageName (Effect ID: ${effect.id}, enabled=$enabled)")
            } catch (t: Throwable) {
                Log.e(TAG, "Error configuring effect on session $sessionId: ${t.message}")
                try { effect.release() } catch (_: Throwable) {}
            }
        }
    }

    fun onSessionClose(sessionId: Int, packageName: String?) {
        if (sessionId <= 0 || sessionId == AudioEffect.ERROR_BAD_VALUE) {
            return
        }
        sessionEffects.remove(sessionId)?.let { effect ->
            try {
                effect.enabled = false
                effect.release()
                Log.i(TAG, "Unhooked and released audio session $sessionId for $packageName")
            } catch (t: Throwable) {
                Log.w(TAG, "Error releasing effect on session $sessionId: ${t.message}")
            }
        }
    }

    fun updateEffectsEnabled(enabled: Boolean) {
        // 1. Sync global effect
        if (globalEffect == null) {
            initGlobalEffect(enabled)
        } else {
            globalEffect?.let { fx ->
                try {
                    fx.enabled = enabled
                    setBypassParameter(fx, enabled)
                } catch (t: Throwable) {
                    Log.w(TAG, "Error updating global effect enabled state: ${t.message}")
                }
            }
        }

        // 2. Sync all active media sessions
        val iterator = sessionEffects.entries.iterator()
        while (iterator.hasNext()) {
            val entry = iterator.next()
            val sid = entry.key
            val fx = entry.value
            try {
                fx.enabled = enabled
                setBypassParameter(fx, enabled)
            } catch (t: Throwable) {
                Log.w(TAG, "Session $sid effect dead or stale, removing: ${t.message}")
                try { fx.release() } catch (_: Throwable) {}
                iterator.remove()
            }
        }

        // 3. Update persistent notification
        val nm = getSystemService(NotificationManager::class.java)
        nm?.notify(NOTIFICATION_ID, buildNotification(enabled))

        Log.i(TAG, "Synced enabled=$enabled across global effect (id=${globalEffect?.id}) and ${sessionEffects.size} active sessions")
    }

    private fun createAudioEffect(sessionId: Int): AudioEffect? {
        return try {
            val constructor = AudioEffect::class.java.getDeclaredConstructor(
                UUID::class.java,
                UUID::class.java,
                Int::class.javaPrimitiveType,
                Int::class.javaPrimitiveType
            )
            constructor.isAccessible = true
            constructor.newInstance(
                EasyTuneController.EASYTUNE_TYPE_UUID,
                EasyTuneController.EASYTUNE_IMPL_UUID,
                0,
                sessionId
            ) as AudioEffect
        } catch (t: Throwable) {
            Log.e(TAG, "AudioEffect instantiation failed on session $sessionId: ${t.message}")
            null
        }
    }

    private fun setBypassParameter(effect: AudioEffect?, enabled: Boolean) {
        if (effect == null) return
        try {
            val paramBytes = ByteBuffer.allocate(4).order(ByteOrder.nativeOrder()).putInt(EasyTuneController.EASYTUNE_PARAM_BYPASS).array()
            val valueBytes = ByteBuffer.allocate(4).order(ByteOrder.nativeOrder()).putInt(if (enabled) 1 else 0).array()
            val method = AudioEffect::class.java.getMethod("setParameter", ByteArray::class.java, ByteArray::class.java)
            method.invoke(effect, paramBytes, valueBytes)
        } catch (e: Throwable) {
            // Not fatal; fx.enabled toggles the effect directly via audioserver
            Log.d(TAG, "setParameter note: ${e.message}")
        }
    }

    companion object {
        private const val TAG = "EasyTuneService"
        const val NOTIFICATION_ID = 1001
        const val CHANNEL_ID = "easytune_service"
        const val ACTION_START_SERVICE = "com.easytune.a20.action.START_SERVICE"
        const val ACTION_SYNC_STATE = "com.easytune.a20.action.SYNC_STATE"

        @Volatile
        var instance: EasyTuneService? = null
            private set

        fun start(context: Context) {
            val intent = Intent(context, EasyTuneService::class.java).apply {
                action = ACTION_START_SERVICE
            }
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (t: Throwable) {
                Log.e(TAG, "Failed to start EasyTuneService: ${t.message}", t)
            }
        }

        fun syncState(context: Context, enabled: Boolean) {
            val currentInstance = instance
            if (currentInstance != null) {
                currentInstance.updateEffectsEnabled(enabled)
            } else {
                val intent = Intent(context, EasyTuneService::class.java).apply {
                    action = ACTION_SYNC_STATE
                    putExtra(EasyTuneController.EXTRA_ENABLED, enabled)
                }
                try {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        context.startForegroundService(intent)
                    } else {
                        context.startService(intent)
                    }
                } catch (t: Throwable) {
                    Log.e(TAG, "Failed to dispatch sync intent to EasyTuneService: ${t.message}", t)
                }
            }
        }
    }
}
