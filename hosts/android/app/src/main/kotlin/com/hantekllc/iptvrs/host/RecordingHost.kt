package com.hantekllc.iptvrs.host

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Live-viewing lifecycle, plus retirement of alarms left by older versions. */
object RecordingHost {
    @JvmStatic external fun suspendViewing(path: String)
    @JvmStatic external fun resumeViewing(path: String): Boolean

    fun attach(context: Context) {
        retireSchedules(context)
    }

    @JvmStatic @Synchronized
    fun retireSchedules(context: Context): Boolean {
        val preferences = context.getSharedPreferences("recording-host", Context.MODE_PRIVATE)
        if (preferences.getBoolean("recording-retired", false)) return false
        return try {
            val alarm = PendingIntent.getBroadcast(
                context,
                471,
                Intent(context, RecordingAlarm::class.java),
                PendingIntent.FLAG_NO_CREATE or PendingIntent.FLAG_IMMUTABLE,
            )
            if (alarm != null) {
                context.getSystemService(AlarmManager::class.java).cancel(alarm)
                alarm.cancel()
            }
            preferences.edit().remove("next").putBoolean("recording-retired", true).commit()
        } catch (_: RuntimeException) {
            false
        }
    }
}

/** An already-delivered legacy alarm can only retire itself. */
class RecordingAlarm : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        RecordingHost.retireSchedules(context)
    }
}
