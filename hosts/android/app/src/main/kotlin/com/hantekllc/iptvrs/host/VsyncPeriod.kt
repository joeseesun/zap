package com.hantekllc.iptvrs.host

import android.content.Context
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import android.view.Display

/**
 * The default display's vsync period, for [FrameGate]. On API 33+ from this
 * object's own [Choreographer] vsync callback (the spacing of the frame
 * timelines it reports), so a refresh-rate change is seen at the next
 * sample; below that from the display's refresh rate. Sampled on the main
 * thread at [start], whenever the display changes, and every
 * [RESAMPLE_MS]; read from any thread ([periodNs]).
 */
internal class VsyncPeriod(
    context: Context,
) {
    companion object {
        const val RESAMPLE_MS = 2_000L
    }

    /** The period in ns; 0 while unknown. */
    @Volatile var periodNs = 0L
        private set

    private val main = Handler(Looper.getMainLooper())
    private val displays = context.applicationContext.getSystemService(DisplayManager::class.java)
    private var running = false

    private val listener =
        object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) {}

            override fun onDisplayRemoved(displayId: Int) {}

            override fun onDisplayChanged(displayId: Int) {
                if (displayId == Display.DEFAULT_DISPLAY) sample()
            }
        }

    private val resample =
        object : Runnable {
            override fun run() {
                sample()
                main.postDelayed(this, RESAMPLE_MS)
            }
        }

    /** Starts sampling (main thread). */
    fun start() {
        if (running) return
        running = true
        displays?.registerDisplayListener(listener, main)
        resample.run()
    }

    /** Stops sampling (main thread); the last period stays. */
    fun stop() {
        if (!running) return
        running = false
        displays?.unregisterDisplayListener(listener)
        main.removeCallbacks(resample)
        if (Build.VERSION.SDK_INT >= 33) {
            (vsyncCallback as? Choreographer.VsyncCallback)?.let { Choreographer.getInstance().removeVsyncCallback(it) }
        }
    }

    /** The one vsync callback (API 33+), posted once per sample. */
    private val vsyncCallback: Any? =
        if (Build.VERSION.SDK_INT >= 33) {
            Choreographer.VsyncCallback { data ->
                if (!running) return@VsyncCallback
                val timelines = data.frameTimelines
                val spacing =
                    if (timelines.size >= 2) {
                        timelines[1].expectedPresentationTimeNanos - timelines[0].expectedPresentationTimeNanos
                    } else {
                        0L
                    }
                if (spacing > 0L) periodNs = spacing else fromDisplay()
            }
        } else {
            null
        }

    private fun fromDisplay() {
        val hz = displays?.getDisplay(Display.DEFAULT_DISPLAY)?.refreshRate ?: 0f
        periodNs = if (hz > 0f) (1_000_000_000.0 / hz).toLong() else 0L
    }

    private fun sample() {
        if (Build.VERSION.SDK_INT < 33) {
            fromDisplay()
            return
        }
        val callback = vsyncCallback as Choreographer.VsyncCallback
        Choreographer.getInstance().run {
            removeVsyncCallback(callback)
            postVsyncCallback(callback)
        }
    }
}
