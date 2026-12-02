package com.hantekllc.iptvrs.host

import android.app.Activity
import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.display.DisplayManager
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Display
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import java.util.Locale

/**
 * Debug builds only (`src/debug`): a display-mode request and probes for
 * the frame-rate matching experiments, driven over adb. Logged under the
 * `PatinaMode` tag; nothing reaches the app.
 *
 * ```
 * C=com.hantekllc.iptvrs.validation/com.hantekllc.iptvrs.host.DebugDisplayModeReceiver
 * adb shell am broadcast -n $C --ez dump true      # modes, preference, connection
 * adb shell am broadcast -n $C --ez probe true     # log lifecycle, surfaces, displays, audio routes
 * adb shell am broadcast -n $C --ei mode 5         # ask for mode 5 (DisplayModeHost.debugRequest)
 * adb shell am broadcast -n $C --ei mode 0         # ask for no mode
 * ```
 */
class DebugDisplayModeReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        val app = context.applicationContext
        if (intent.getBooleanExtra("dump", false)) dump(app)
        if (intent.getBooleanExtra("probe", false)) DebugProbes.install(app as Application)
        if (intent.hasExtra("mode")) {
            val mode = intent.getIntExtra("mode", 0)
            val host = DisplayModeHost.current()
            if (host == null) {
                say("request: no activity")
            } else {
                say("request mode $mode at ${SystemClock.elapsedRealtime()}")
                host.debugRequest(mode.takeIf { it > 0 })
            }
        }
    }

    private fun dump(context: Context) {
        val displays = context.getSystemService(DisplayManager::class.java) ?: return
        val display = displays.getDisplay(Display.DEFAULT_DISPLAY) ?: return
        say("display ${display.displayId} \"${display.name}\" active ${mode(display.mode)}")
        for (m in display.supportedModes) say("  mode ${mode(m)}")
        if (Build.VERSION.SDK_INT >= 31) {
            say("match content frame rate preference: ${preference(displays.matchContentFrameRateUserPreference)}")
            val info = display.deviceProductInfo
            val connection =
                when (info?.connectionToSinkType) {
                    null -> "no product info"
                    0 -> "unknown"
                    1 -> "built-in"
                    2 -> "direct"
                    3 -> "transitive"
                    else -> "other ${info.connectionToSinkType}"
                }
            say("product info: ${info?.name} ${info?.manufacturerPnpId} ${info?.productId}; connection to sink: $connection")
        }
        say("hdr capabilities: ${display.hdrCapabilities?.supportedHdrTypes?.toList()}")
    }

    private fun preference(value: Int): String =
        when (value) {
            0 -> "never"
            1 -> "seamless"
            2 -> "always"
            -1 -> "unknown"
            else -> "other $value"
        }

    companion object {
        const val TAG = "PatinaMode"

        fun mode(m: Display.Mode?): String {
            m ?: return "none"
            val alternatives =
                if (Build.VERSION.SDK_INT >= 31) " alt ${m.alternativeRefreshRates.toList()}" else ""
            val hdr = if (Build.VERSION.SDK_INT >= 34) " hdr ${m.supportedHdrTypes.toList()}" else ""
            val rate = String.format(Locale.ROOT, "%.3f", m.refreshRate)
            return "${m.modeId} ${m.physicalWidth}x${m.physicalHeight}@$rate$alternatives$hdr"
        }
    }
}

private fun say(message: String) {
    Log.i(DebugDisplayModeReceiver.TAG, message)
}

/** Logs what a mode switch does to the app (experiment Q5), once installed. */
private object DebugProbes {
    private var installed = false
    private val main = Handler(Looper.getMainLooper())

    /** Watched once each; weak, so a gone activity's views are not kept. */
    private val surfaces = java.util.Collections.newSetFromMap(java.util.WeakHashMap<SurfaceView, Boolean>())

    fun install(app: Application) {
        if (installed) return
        installed = true
        say("probes installed")
        app.registerActivityLifecycleCallbacks(lifecycle)
        app.getSystemService(DisplayManager::class.java)?.registerDisplayListener(
            object : DisplayManager.DisplayListener {
                override fun onDisplayAdded(id: Int) = say("display $id added")

                override fun onDisplayRemoved(id: Int) = say("display $id removed")

                override fun onDisplayChanged(id: Int) {
                    val d = app.getSystemService(DisplayManager::class.java)?.getDisplay(id)
                    say("display $id changed, active ${DebugDisplayModeReceiver.mode(d?.mode)}")
                }
            },
            main,
        )
        app.getSystemService(AudioManager::class.java)?.registerAudioDeviceCallback(
            object : AudioDeviceCallback() {
                override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) {
                    for (d in added) say("audio device added: type ${d.type} \"${d.productName}\" sink ${d.isSink}")
                }

                override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) {
                    for (d in removed) say("audio device removed: type ${d.type} \"${d.productName}\" sink ${d.isSink}")
                }
            },
            main,
        )
        androidx.core.content.ContextCompat.registerReceiver(
            app,
            object : BroadcastReceiver() {
                override fun onReceive(
                    context: Context,
                    intent: Intent,
                ) {
                    say("${intent.action}: state ${intent.getIntExtra("android.media.extra.AUDIO_PLUG_STATE", -1)}")
                }
            },
            IntentFilter().apply {
                addAction(AudioManager.ACTION_HDMI_AUDIO_PLUG)
                addAction(AudioManager.ACTION_HEADSET_PLUG)
                addAction(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            },
            androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        // The activity already running: its surfaces now.
        DisplayModeHost.currentRoot()?.let(::watchSurfaces)
    }

    private val lifecycle =
        object : Application.ActivityLifecycleCallbacks {
            private fun log(
                a: Activity,
                what: String,
            ) = say("activity ${a.javaClass.simpleName}@${System.identityHashCode(a)} $what")

            override fun onActivityCreated(
                a: Activity,
                state: Bundle?,
            ) = log(a, "created (state ${state != null})")

            override fun onActivityStarted(a: Activity) = log(a, "started")

            override fun onActivityResumed(a: Activity) {
                log(a, "resumed")
                watchSurfaces(a.window.decorView)
            }

            override fun onActivityPaused(a: Activity) = log(a, "paused")

            override fun onActivityStopped(a: Activity) = log(a, "stopped")

            override fun onActivitySaveInstanceState(
                a: Activity,
                state: Bundle,
            ) = Unit

            override fun onActivityDestroyed(a: Activity) = log(a, "destroyed")
        }

    private fun watchSurfaces(view: View) {
        if (view is SurfaceView && surfaces.add(view)) {
            val id = System.identityHashCode(view)
            say("surface $id watched (valid ${view.holder.surface?.isValid})")
            view.holder.addCallback(
                object : SurfaceHolder.Callback {
                    override fun surfaceCreated(holder: SurfaceHolder) = say("surface $id created")

                    override fun surfaceChanged(
                        holder: SurfaceHolder,
                        format: Int,
                        width: Int,
                        height: Int,
                    ) = say("surface $id changed ${width}x$height format $format")

                    override fun surfaceDestroyed(holder: SurfaceHolder) = say("surface $id destroyed")
                },
            )
        }
        if (view is ViewGroup) for (i in 0 until view.childCount) watchSurfaces(view.getChildAt(i))
    }
}
