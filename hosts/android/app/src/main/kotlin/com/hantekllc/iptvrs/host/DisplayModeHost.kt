package com.hantekllc.iptvrs.host

import android.app.Activity
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Display
import android.view.View
import java.lang.ref.WeakReference
import java.util.Locale

/**
 * Executes the app's display-mode requests for one activity's window
 * (`tv.device` prop `displayMode`, used by [DeviceComponent]): it sets or
 * clears the window's `preferredDisplayModeId`, reads the display's active
 * mode and says what became of each request. The app's policy decides
 * which mode, when and for how long (`iptv-presentation`); this host only
 * executes. It never pauses, stops or reopens a stream: the players play
 * on through a switch.
 *
 * A request (`{modeId | null, request}`) is answered by `displayMode`
 * events `{request, state, active}`:
 * - `applied`: the display's active mode is the one asked for (or, for a
 *   cleared request, the window no longer asks for one);
 * - `pending`: the window asks for the mode and the display does not show
 *   it yet. The host polls the active mode until it does (it does not
 *   depend on display callbacks: from Android 16 they no longer carry
 *   refresh-rate changes unless asked for). A mode that never comes stays
 *   pending: the policy's deadline decides, not the host;
 * - `rejected`: refused at once, nothing changed: not a TV (mode requests
 *   are refused on phones and tablets whatever the app asks), no display,
 *   or a mode the display does not list. An earlier request stays held.
 *
 * The system's "match content frame rate" setting at Never holds requests
 * back (the window's request would switch regardless, so the host
 * enforces it too): a request then, or one held when a return or the
 * focus finds the setting turned Never, leaves the window asking for no
 * mode and is answered `pending`. The app learns the setting from the
 * `display` fact and releases; a `rejected` would mark the rate failed.
 *
 * Each request is answered once per state change; a repeated or older
 * request id is no request (props can be sent again). A mode once applied
 * that the display later stops showing is `pending` again for the same
 * request, and `applied` once it is back, except for a few seconds after
 * the host's own request ([SETTLE_MS]): a switch can show passing modes
 * and display events of its own making, and those are not news. Callbacks
 * for another display are ignored. While the activity is stopped nothing
 * is verified (the system shows its own mode behind another app): a
 * request made then is `pending`, and the request stays set on the window,
 * so it applies again on return. A return is settled like a request: the
 * mode the window brings back is not reported lost for [SETTLE_MS].
 *
 * Request ids increase for the life of one mount of the app's component
 * ([attached] starts the count again). A repeated request for the mode the
 * window already asks for goes to the window again, but the system ignores
 * an unchanged vote: in effect the host checks the mode again.
 */
internal class DisplayModeHost(
    private val screen: Screen,
    /** Mode requests are honored only on a TV. */
    private val tv: Boolean,
    private val clock: () -> Long,
    private val timer: Timer,
    private val logger: (String) -> Unit,
) {
    /** The window and its display, as the host uses them; a fake in tests. */
    interface Screen {
        /** The display the window is on, or null without one. */
        val displayId: Int?

        /** The display's active mode id, or null without a display. */
        fun activeMode(): Int?

        /** The ids of the modes the display lists. */
        fun supportedModes(): Set<Int>

        /** Sets the window's preferred mode; 0 asks for none. */
        fun prefer(modeId: Int)

        /** A mode for the log: `1920x1080@59.94`. */
        fun describe(modeId: Int?): String = modeId?.toString() ?: "none"

        /** The system's "match content frame rate" setting is Never (Android 12+). */
        fun systemSaysNever(): Boolean = false
    }

    /** Main-thread scheduling; a fake in tests. */
    interface Timer {
        fun post(
            delayMs: Long,
            task: Runnable,
        )

        fun cancel(task: Runnable)
    }

    /** Receives the `displayMode` events. Debug requests ([debugRequest]) are only logged. */
    var listener: ((DeviceEvent.DisplayMode) -> Unit)? = null

    /** What the window asks for. */
    private data class Held(
        val modeId: Int,
        /** The app's request id; null for a debug request. */
        val request: Long?,
        /** When the window last asked for it (the request, or a return): for the log. */
        var since: Long,
        var state: DisplayModeState,
    )

    private var held: Held? = null

    /** The newest app request id seen. */
    private var lastRequest = 0L

    /** Until when the display's changes are taken as the host's own making. */
    private var settleUntil = Long.MIN_VALUE

    /** Until when a pending mode is polled. */
    private var pollUntil = Long.MIN_VALUE

    private var started = true
    private var destroyed = false

    private val poll = Runnable { tick() }

    /**
     * The app's component mounted and listens: its request ids start
     * again (a new mount counts from 1).
     */
    fun attached(listener: (DeviceEvent.DisplayMode) -> Unit) {
        this.listener = listener
        lastRequest = 0
    }

    /**
     * The app's request `request`: show `modeId`, or ask for no mode
     * (null). Older or repeated request ids are ignored.
     */
    fun request(
        modeId: Int?,
        request: Long,
    ) {
        if (destroyed || request <= lastRequest) return
        lastRequest = request
        execute(modeId, request)
    }

    /** A debug-build request (`DebugDisplayModeReceiver`): logged, never reported to the app. */
    fun debugRequest(modeId: Int?) {
        if (!destroyed) execute(modeId, null)
    }

    private fun execute(
        modeId: Int?,
        request: Long?,
    ) {
        val now = clock()
        val active = screen.activeMode()
        if (tv && modeId == null) {
            // Asking for no mode needs no display: a request left on the
            // window would apply again when the display comes back.
            timer.cancel(poll)
            screen.prefer(0)
            held = null
            log(request, "cleared, active ${screen.describe(active)}")
            if (request != null) listener?.invoke(DeviceEvent.DisplayMode(request, DisplayModeState.APPLIED, active))
            return
        }
        // The system's Never comes first: whatever the mode, nothing is
        // asked of the window, and nothing is failed.
        if (tv && active != null && modeId != null && screen.systemSaysNever()) {
            timer.cancel(poll)
            // Held back: the window's request would switch regardless of
            // the setting. `pending`, not `rejected`: the app learns the
            // setting from the `display` fact, then releases (a refusal
            // would mark the rate failed).
            if (held != null) screen.prefer(0)
            held = null
            log(request, "mode ${screen.describe(modeId)} held back: the system's setting is Never")
            if (request != null) listener?.invoke(DeviceEvent.DisplayMode(request, DisplayModeState.PENDING, active))
            return
        }
        val refusal =
            when {
                !tv -> "not a TV"
                active == null -> "no display"
                modeId !in screen.supportedModes() -> "mode $modeId not listed"
                else -> null
            }
        if (refusal != null || modeId == null) {
            log(request, "mode ${screen.describe(modeId)} rejected: $refusal")
            if (request != null) listener?.invoke(DeviceEvent.DisplayMode(request, DisplayModeState.REJECTED, active))
            return
        }
        timer.cancel(poll)
        // Set again even when the window already asks for it: a re-assert.
        screen.prefer(modeId)
        // Stopped, the system's own mode shows: nothing can be verified.
        val state = if (started && active == modeId) DisplayModeState.APPLIED else DisplayModeState.PENDING
        held = Held(modeId, request, now, state)
        settleUntil = now + SETTLE_MS
        log(request, "mode ${screen.describe(modeId)} ${state.wire}, active ${screen.describe(active)}")
        report(active)
        watch(now)
    }

    /**
     * Polls the active mode while a mode is held and the activity started:
     * often while it is pending (until [POLL_LIMIT_MS] after the request
     * or the last change) or settling, then slowly, so a mode lost or
     * arriving later is seen without display callbacks.
     */
    private fun watch(now: Long) {
        pollUntil = now + POLL_LIMIT_MS
        schedule()
    }

    private fun schedule() {
        timer.cancel(poll)
        val h = held ?: return
        if (!started || destroyed) return
        val now = clock()
        when {
            // Settling (after a request or a return): read often, so a
            // mode that stays away is seen as soon as the settling ends.
            h.state == DisplayModeState.APPLIED && now < settleUntil -> timer.post(POLL_MS, poll)
            h.state == DisplayModeState.APPLIED -> timer.post(HELD_POLL_MS, poll)
            now < pollUntil -> timer.post(POLL_MS, poll)
            // Pending for long: still held, so a late arrival is seen.
            else -> timer.post(HELD_POLL_MS, poll)
        }
    }

    private fun tick() {
        verify()
        schedule()
    }

    /**
     * Compares the display's active mode with the held request and
     * reports a change of state.
     */
    private fun verify() {
        val h = held ?: return
        if (destroyed || !started) return
        val now = clock()
        val active = screen.activeMode()
        val next = if (active == h.modeId) DisplayModeState.APPLIED else DisplayModeState.PENDING
        if (next == h.state) return
        if (next == DisplayModeState.PENDING && now < settleUntil) return
        h.state = next
        val ms = now - h.since
        log(h.request, "mode ${screen.describe(h.modeId)} ${next.wire} after $ms ms, active ${screen.describe(active)}")
        report(active)
        if (next == DisplayModeState.PENDING) pollUntil = now + POLL_LIMIT_MS
        schedule()
    }

    private fun report(active: Int?) {
        val h = held ?: return
        val request = h.request ?: return
        listener?.invoke(DeviceEvent.DisplayMode(request, h.state, active))
    }

    /** A display was added, removed or changed (`DisplayManager.DisplayListener`). */
    fun displayChanged(displayId: Int) {
        if (displayId != screen.displayId) return
        verify()
        if (held?.state == DisplayModeState.PENDING) watch(clock())
    }

    /** The window regained the focus (back from the system's settings, a dialog). */
    fun focused() {
        if (!dropIfNever()) verify()
    }

    /**
     * The system's setting turned Never while a mode was held: the window
     * asks for none any more, and the request is answered `pending`.
     */
    private fun dropIfNever(): Boolean {
        val h = held ?: return false
        if (destroyed || !screen.systemSaysNever()) return false
        timer.cancel(poll)
        screen.prefer(0)
        held = null
        log(h.request, "mode ${screen.describe(h.modeId)} held back: the system's setting is Never")
        h.request?.let { listener?.invoke(DeviceEvent.DisplayMode(it, DisplayModeState.PENDING, screen.activeMode())) }
        return true
    }

    /**
     * Activity `onStart` / `onStop`. Stopped, the system shows its own
     * mode: nothing is verified or reported, and the request stays on the
     * window. Started again, the request applies again and is verified.
     */
    fun started(on: Boolean) {
        if (on == started) return
        started = on
        if (!on) {
            timer.cancel(poll)
            return
        }
        if (dropIfNever()) return
        val h = held ?: return
        val now = clock()
        settleUntil = now + SETTLE_MS
        h.since = now
        // A mode lost while stopped comes back by itself: an applied one
        // stays applied while it settles; a pending one may be there now.
        verify()
        watch(now)
    }

    /** The activity is going: the window asks for no mode any more. */
    fun destroy() {
        if (destroyed) return
        timer.cancel(poll)
        if (held != null) screen.prefer(0)
        held = null
        destroyed = true
        listener = null
        if (current?.get() === this) {
            current = null
            root = null
        }
    }

    private fun log(
        request: Long?,
        what: String,
    ) {
        val who = request?.let { "request $it" } ?: "debug request"
        logger("iptv display mode: $who: $what")
    }

    companion object {
        private const val TAG = "nsh"

        /** How often a pending mode is read. */
        const val POLL_MS = 250L

        /** How long a pending mode is polled after a request or a change. */
        const val POLL_LIMIT_MS = 20_000L

        /** How often an applied mode is read again while it is held. */
        const val HELD_POLL_MS = 2_000L

        /**
         * After a request (or a return), how long the display's changes are
         * taken as the switch's own making: a mode once applied is not
         * reported lost in that time.
         */
        const val SETTLE_MS = 5_000L

        /** The live host and its window, for the debug receiver only. */
        @Volatile
        private var current: WeakReference<DisplayModeHost>? = null

        @Volatile
        private var root: WeakReference<View>? = null

        internal fun current(): DisplayModeHost? = current?.get()

        /** The live window's views, for the debug probes only. */
        internal fun currentRoot(): View? = root?.get()

        /** The host for `activity`'s window. */
        fun attach(activity: Activity): DisplayModeHost {
            val main = Handler(Looper.getMainLooper())
            val host =
                DisplayModeHost(
                    ActivityScreen(activity),
                    tv = CaptureLimits.tv(activity),
                    clock = SystemClock::elapsedRealtime,
                    timer =
                        object : Timer {
                            override fun post(
                                delayMs: Long,
                                task: Runnable,
                            ) {
                                main.postDelayed(task, delayMs)
                            }

                            override fun cancel(task: Runnable) = main.removeCallbacks(task)
                        },
                    logger = { Log.i(TAG, it) },
                )
            current = WeakReference(host)
            root = WeakReference(activity.window.decorView)
            return host
        }
    }
}

/** [DisplayModeHost.Screen] on an activity's window and the display it is on. */
private class ActivityScreen(
    private val activity: Activity,
) : DisplayModeHost.Screen {
    /** The window's display while it is connected: a removed one keeps its last modes. */
    private fun display(): Display? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            runCatching { activity.display }.getOrNull()
        } else {
            @Suppress("DEPRECATION")
            activity.windowManager.defaultDisplay
        }?.takeIf { it.isValid }

    override val displayId: Int? get() = display()?.displayId

    override fun activeMode(): Int? = display()?.mode?.modeId

    override fun supportedModes(): Set<Int> =
        display()
            ?.supportedModes
            ?.mapTo(HashSet()) { it.modeId }
            .orEmpty()

    override fun prefer(modeId: Int) {
        val window = activity.window ?: return
        val attributes = window.attributes
        attributes.preferredDisplayModeId = modeId
        // Given again even when unchanged: a re-assert reaches the window manager.
        window.attributes = attributes
    }

    override fun systemSaysNever(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return false
        val manager = activity.getSystemService(DisplayManager::class.java) ?: return false
        return manager.matchContentFrameRateUserPreference == DisplayManager.MATCH_CONTENT_FRAMERATE_NEVER
    }

    override fun describe(modeId: Int?): String {
        val mode = display()?.supportedModes?.firstOrNull { it.modeId == modeId } ?: return modeId?.toString() ?: "none"
        return "$modeId (${mode.physicalWidth}x${mode.physicalHeight}@${String.format(Locale.ROOT, "%.3f", mode.refreshRate)})"
    }
}
