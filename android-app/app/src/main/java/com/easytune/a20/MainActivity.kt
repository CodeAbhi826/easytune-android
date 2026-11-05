package com.easytune.a20

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.view.HapticFeedbackConstants
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

class MainActivity : Activity() {

    private lateinit var rootLayout: LinearLayout
    private lateinit var toggleContainer: FrameLayout
    private lateinit var toggleButton: FrameLayout
    private lateinit var powerIcon: ImageView
    private lateinit var statusText: TextView
    private lateinit var descriptionText: TextView
    private lateinit var deviceBadge: TextView

    private val stateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val enabled = intent?.getBooleanExtra(EasyTuneController.EXTRA_ENABLED, true)
                ?: EasyTuneController.isEasyTuneEnabled(this@MainActivity)
            updateUI(enabled)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // AMOLED Black window background
        window.statusBarColor = Color.parseColor("#0B0F17")
        window.navigationBarColor = Color.parseColor("#0B0F17")

        EasyTuneService.start(this)
        buildUI()
        val initialEnabled = EasyTuneController.isEasyTuneEnabled(this)
        updateUI(initialEnabled)
    }

    override fun onResume() {
        super.onResume()
        EasyTuneService.start(this)
        val filter = IntentFilter(EasyTuneController.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(stateReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(stateReceiver, filter)
        }
        val isEnabled = EasyTuneController.isEasyTuneEnabled(this)
        updateUI(isEnabled)
    }

    override fun onPause() {
        super.onPause()
        try {
            unregisterReceiver(stateReceiver)
        } catch (_: IllegalArgumentException) {}
    }

    private fun buildUI() {
        val density = resources.displayMetrics.density

        // Root Layout: Vertical, Centered, AMOLED Background
        rootLayout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#0B0F17"))
            setPadding((24 * density).toInt(), (48 * density).toInt(), (24 * density).toInt(), (48 * density).toInt())
        }

        // App Title
        val title = TextView(this).apply {
            text = "EasyTune"
            setTextColor(Color.WHITE)
            textSize = 28f
            typeface = android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.NORMAL)
            gravity = Gravity.CENTER
        }
        rootLayout.addView(title)

        // Device Target Badge
        deviceBadge = TextView(this).apply {
            text = "DEVICE SPEAKER"
            setTextColor(Color.parseColor("#64748B"))
            textSize = 11f
            typeface = android.graphics.Typeface.create("sans-serif-bold", android.graphics.Typeface.NORMAL)
            gravity = Gravity.CENTER
            letterSpacing = 0.15f
            setPadding(0, (6 * density).toInt(), 0, (64 * density).toInt())
        }
        rootLayout.addView(deviceBadge)

        // Center Button Container (180dp circular toggle)
        val buttonSize = (180 * density).toInt()
        toggleContainer = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(buttonSize, buttonSize).apply {
                gravity = Gravity.CENTER
            }
        }

        toggleButton = FrameLayout(this).apply {
            layoutParams = FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                it.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                val newState = EasyTuneController.toggle(this@MainActivity)
                updateUI(newState)
            }
        }

        // Inner Power SVG / Symbol Icon
        val iconSize = (72 * density).toInt()
        powerIcon = ImageView(this).apply {
            layoutParams = FrameLayout.LayoutParams(iconSize, iconSize, Gravity.CENTER)
            setImageResource(android.R.drawable.ic_lock_power_off)
        }
        toggleButton.addView(powerIcon)
        toggleContainer.addView(toggleButton)
        rootLayout.addView(toggleContainer)

        // Status Header Label
        statusText = TextView(this).apply {
            textSize = 15f
            typeface = android.graphics.Typeface.create("sans-serif-bold", android.graphics.Typeface.NORMAL)
            gravity = Gravity.CENTER
            letterSpacing = 0.05f
            setPadding(0, (56 * density).toInt(), 0, (8 * density).toInt())
        }
        rootLayout.addView(statusText)

        // Description Subtitle
        descriptionText = TextView(this).apply {
            textSize = 13f
            setTextColor(Color.parseColor("#94A3B8"))
            gravity = Gravity.CENTER
            typeface = android.graphics.Typeface.create("sans-serif", android.graphics.Typeface.NORMAL)
        }
        rootLayout.addView(descriptionText)

        setContentView(rootLayout)
    }

    private fun updateUI(enabled: Boolean) {
        val density = resources.displayMetrics.density

        val glowDrawable = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            if (enabled) {
                // Active State: Emerald Glow Ring (#10B981) + Slate center
                setColor(Color.parseColor("#064E3B")) // Dark emerald container
                setStroke((4 * density).toInt(), Color.parseColor("#10B981")) // Bright emerald ring
            } else {
                // Bypassed State: Muted Slate Ring (#334155)
                setColor(Color.parseColor("#1E293B")) // Muted dark slate
                setStroke((3 * density).toInt(), Color.parseColor("#475569")) // Muted slate ring
            }
        }
        toggleButton.background = glowDrawable

        if (enabled) {
            powerIcon.setColorFilter(Color.parseColor("#34D399")) // Bright mint icon
            statusText.text = "ACTIVE"
            statusText.setTextColor(Color.parseColor("#10B981"))
            descriptionText.text = "Dynamic Speaker & Lecture Tuning\nZero-Latency Chebyshev Harmonic Bass"
        } else {
            powerIcon.setColorFilter(Color.parseColor("#64748B")) // Slate icon
            statusText.text = "BYPASSED"
            statusText.setTextColor(Color.parseColor("#94A3B8"))
            descriptionText.text = "Stock Speaker Output\nPre-tuned DSP chain bypassed"
        }
    }
}
