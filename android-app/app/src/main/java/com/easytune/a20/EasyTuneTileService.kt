package com.easytune.a20

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.os.Build

class EasyTuneTileService : TileService() {

    private val stateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            updateTileState()
        }
    }

    override fun onStartListening() {
        super.onStartListening()
        val isEnabled = EasyTuneController.isEasyTuneEnabled(this)
        if (isEnabled) {
            EasyTuneService.start(this)
        }
        val filter = IntentFilter(EasyTuneController.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(stateReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(stateReceiver, filter)
        }
        updateTileState()
    }

    override fun onStopListening() {
        super.onStopListening()
        try {
            unregisterReceiver(stateReceiver)
        } catch (_: IllegalArgumentException) {}
    }

    override fun onClick() {
        super.onClick()
        val isEnabled = EasyTuneController.toggle(this)
        if (isEnabled) {
            EasyTuneService.start(this)
        }
        updateTileUI(isEnabled)
    }

    private fun updateTileState() {
        val isEnabled = EasyTuneController.isEasyTuneEnabled(this)
        updateTileUI(isEnabled)
    }

    private fun updateTileUI(isEnabled: Boolean) {
        val tile = qsTile ?: return
        tile.state = if (isEnabled) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.label = "EasyTune"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            tile.subtitle = if (isEnabled) "On" else "Off"
        }
        tile.updateTile()
    }
}
