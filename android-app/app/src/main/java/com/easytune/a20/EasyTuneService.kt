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
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import java.lang.reflect.Constructor
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Method
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * 24/7 Persistent Background Audio Service for EasyTune.
 *
 * Implements the proven daemon architecture of Viper4Android / JamesDSP:
 * 1. Runs as a persistent foreground service with a minimal low-priority notification.
 * 2. Maintains the permanent global AudioEffect instance on session 0 in memory.
 * 3. Listens to media player audio sessions (OPEN_AUDIO_EFFECT_CONTROL_SESSION and
 *    CLOSE_AUDIO_EFFECT_CONTROL_SESSION) and attaches per-session AudioEffect instances.
 * 4. Automatically monitors persist.sys.easytune.enable and syncs enabled/bypass state
 *    across session 0 and all active session effects.
 * 5. Automatically detects audioserver death/restarts and seamlessly re-binds effect instances.
 */
class EasyTuneService : Service() {

    private var globalEffect: AudioEffect? = null
    private val sessionEffects = ConcurrentHashMap<Int, AudioEffect>()
    private val pendingRetries = ConcurrentHashMap<Int, Runnable>()

    private val mainHandler = Handler(Looper.getMainLooper())
    private var lastKnownEnabled: Boolean? = null

    // Reflection cache for AudioEffect constructor and setParameter
    private var audioEffectConstructor: Constructor<AudioEffect>? = null
    private var setParameterByteMethod: Method? = null
    private var setParameterIntMethod: Method? = null

    private val sessionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent == null) return
            val action = intent.action ?: return
            val sessionId = intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION, AudioEffect.ERROR_BAD_VALUE)
            val packageName = intent.getStringExtra(AudioEffect.EXTRA_PACKAGE_NAME) ?: "unknown"
            when (action) {
                AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION -> onSessionOpen(sessionId, packageName)
                AudioEffect.ACTION_CLOSE_AUDIO_EFFECT_CONTROL_SESSION -> onSessionClose(sessionId, packageName)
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

    // Periodic state monitor: detects external persist.sys.easytune.enable toggles or audioserver restarts
    private val statePollRunnable = object : Runnable {
        override fun run() {
            try {
                val currentEnabled = EasyTuneController.isEasyTuneEnabled(this@EasyTuneService)
                if (lastKnownEnabled != currentEnabled) {
                    Log.i(TAG, "External state toggle detected: enabled=$currentEnabled")
                    updateEffectsEnabled(currentEnabled)
                    // Broadcast to update UI and Quick Settings tile
                    val intent = Intent(EasyTuneController.ACTION_STATE_CHANGED).apply {
                        putExtra(EasyTuneController.EXTRA_ENABLED, currentEnabled)
                        setPackage(packageName)
                    }
                    sendBroadcast(intent)
                } else if (!isEffectAlive(globalEffect)) {
                    Log.w(TAG, "Global AudioEffect(0) missing or dead, re-initializing...")
                    initGlobalEffect(currentEnabled)
                }
            } catch (t: Throwable) {
                Log.w(TAG, "State poll error: ${t.message}")
            }
            mainHandler.postDelayed(this, POLL_INTERVAL_MS)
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

        // Register state receiver for app-internal state updates
        val stateFilter = IntentFilter(EasyTuneController.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(stateReceiver, stateFilter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(stateReceiver, stateFilter)
        }

        // Initialize global effect on session 0
        initGlobalEffect(isEnabled)
        lastKnownEnabled = isEnabled

        // Start periodic monitor for persist.sys.easytune.enable and audioserver health
        mainHandler.postDelayed(statePollRunnable, POLL_INTERVAL_MS)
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
                if (!isEffectAlive(globalEffect)) {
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
        mainHandler.removeCallbacks(statePollRunnable)

        // Cancel all pending retries
        for (runnable in pendingRetries.values) {
            mainHandler.removeCallbacks(runnable)
        }
        pendingRetries.clear()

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

    @Synchronized
    private fun initGlobalEffect(enabled: Boolean = EasyTuneController.isEasyTuneEnabled(this)) {
        try {
            if (globalEffect == null || !isEffectAlive(globalEffect)) {
                try { globalEffect?.release() } catch (_: Throwable) {}
                globalEffect = createAudioEffect(0)
            }
            globalEffect?.let { fx ->
                fx.enabled = enabled
                setBypassParameter(fx, enabled)
                Log.i(TAG, "Global AudioEffect(0) active (Effect ID: ${fx.id}, enabled=$enabled)")
            }
        } catch (t: Throwable) {
            val cause = if (t is InvocationTargetException) (t.targetException ?: t) else t
            Log.e(TAG, "Failed to initialize global AudioEffect(0): ${cause.javaClass.simpleName}: ${cause.message}", cause)
            try { globalEffect?.release() } catch (_: Throwable) {}
            globalEffect = null
        }
    }

    fun onSessionOpen(sessionId: Int, packageName: String?, retryCount: Int = 0) {
        if (sessionId <= 0 || sessionId == AudioEffect.ERROR_BAD_VALUE) {
            return
        }
        if (sessionEffects.containsKey(sessionId)) {
            Log.d(TAG, "Session $sessionId already hooked")
            return
        }

        val enabled = EasyTuneController.isEasyTuneEnabled(this)
        val effect = createAudioEffect(sessionId)
        if (effect != null) {
            try {
                effect.enabled = enabled
                setBypassParameter(effect, enabled)
                sessionEffects[sessionId] = effect
                pendingRetries.remove(sessionId)?.let { mainHandler.removeCallbacks(it) }
                Log.i(TAG, "Hooked audio session $sessionId for $packageName (Effect ID: ${effect.id}, enabled=$enabled)")
            } catch (t: Throwable) {
                Log.e(TAG, "Error configuring effect on session $sessionId: ${t.message}")
                try { effect.release() } catch (_: Throwable) {}
            }
        } else if (retryCount < MAX_SESSION_RETRIES) {
            // Media player may have broadcast OPEN_SESSION before AudioFlinger finalized track creation.
            // Schedule an asynchronous retry.
            val nextRetry = retryCount + 1
            val delayMs = nextRetry * 150L
            Log.d(TAG, "Session $sessionId not ready yet in AudioFlinger, retrying in ${delayMs}ms (attempt $nextRetry/$MAX_SESSION_RETRIES)...")
            val retryRunnable = Runnable {
                pendingRetries.remove(sessionId)
                onSessionOpen(sessionId, packageName, nextRetry)
            }
            pendingRetries[sessionId] = retryRunnable
            mainHandler.postDelayed(retryRunnable, delayMs)
        }
    }

    fun onSessionClose(sessionId: Int, packageName: String?) {
        if (sessionId <= 0 || sessionId == AudioEffect.ERROR_BAD_VALUE) {
            return
        }
        pendingRetries.remove(sessionId)?.let { mainHandler.removeCallbacks(it) }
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
        lastKnownEnabled = enabled

        // 1. Sync global effect
        if (globalEffect == null || !isEffectAlive(globalEffect)) {
            initGlobalEffect(enabled)
        } else {
            globalEffect?.let { fx ->
                try {
                    fx.enabled = enabled
                    setBypassParameter(fx, enabled)
                } catch (t: Throwable) {
                    Log.w(TAG, "Global effect dead or stale on sync, re-initializing: ${t.message}")
                    try { fx.release() } catch (_: Throwable) {}
                    globalEffect = null
                    initGlobalEffect(enabled)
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

    private fun isEffectAlive(effect: AudioEffect?): Boolean {
        if (effect == null) return false
        return try {
            effect.hasControl()
            true
        } catch (_: Throwable) {
            false
        }
    }

    private fun createAudioEffect(sessionId: Int): AudioEffect? {
        return try {
            if (audioEffectConstructor == null) {
                val constructor = AudioEffect::class.java.getDeclaredConstructor(
                    UUID::class.java,
                    UUID::class.java,
                    Int::class.javaPrimitiveType,
                    Int::class.javaPrimitiveType
                )
                constructor.isAccessible = true
                audioEffectConstructor = constructor
            }
            audioEffectConstructor?.newInstance(
                EasyTuneController.EASYTUNE_TYPE_UUID,
                EasyTuneController.EASYTUNE_IMPL_UUID,
                0,
                sessionId
            )
        } catch (t: Throwable) {
            val cause = if (t is InvocationTargetException) (t.targetException ?: t) else t
            Log.e(TAG, "AudioEffect instantiation failed on session $sessionId: ${cause.javaClass.simpleName}: ${cause.message}")
            null
        }
    }

    private fun setBypassParameter(effect: AudioEffect?, enabled: Boolean) {
        if (effect == null) return
        val bypassVal = if (enabled) 1 else 0

        // Attempt 1: setParameter(int, int) via getDeclaredMethod
        try {
            if (setParameterIntMethod == null) {
                val m = AudioEffect::class.java.getDeclaredMethod(
                    "setParameter",
                    Int::class.javaPrimitiveType,
                    Int::class.javaPrimitiveType
                )
                m.isAccessible = true
                setParameterIntMethod = m
            }
            setParameterIntMethod?.invoke(effect, EasyTuneController.EASYTUNE_PARAM_BYPASS, bypassVal)
            return
        } catch (_: Throwable) {}

        // Attempt 2: setParameter(byte[], byte[]) via getDeclaredMethod
        try {
            if (setParameterByteMethod == null) {
                val m = AudioEffect::class.java.getDeclaredMethod(
                    "setParameter",
                    ByteArray::class.java,
                    ByteArray::class.java
                )
                m.isAccessible = true
                setParameterByteMethod = m
            }
            val paramBytes = ByteBuffer.allocate(4).order(ByteOrder.nativeOrder()).putInt(EasyTuneController.EASYTUNE_PARAM_BYPASS).array()
            val valueBytes = ByteBuffer.allocate(4).order(ByteOrder.nativeOrder()).putInt(bypassVal).array()
            setParameterByteMethod?.invoke(effect, paramBytes, valueBytes)
        } catch (_: Throwable) {
            // Non-fatal: fx.enabled already dispatches EFFECT_CMD_ENABLE/DISABLE directly to native DSP
        }
    }

    companion object {
        private const val TAG = "EasyTuneService"
        const val NOTIFICATION_ID = 1001
        const val CHANNEL_ID = "easytune_service"
        const val ACTION_START_SERVICE = "com.easytune.a20.action.START_SERVICE"
        const val ACTION_SYNC_STATE = "com.easytune.a20.action.SYNC_STATE"
        private const val POLL_INTERVAL_MS = 1500L
        private const val MAX_SESSION_RETRIES = 3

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
