package com.easytune.a20

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action
        if (Intent.ACTION_BOOT_COMPLETED == action ||
            "android.intent.action.QUICKBOOT_POWERON" == action ||
            Intent.ACTION_MY_PACKAGE_REPLACED == action) {
            Log.i("BootReceiver", "Boot / package update completed: starting EasyTuneService and restoring state...")
            EasyTuneService.start(context)
            EasyTuneController.applyState(context)
        }
    }
}
