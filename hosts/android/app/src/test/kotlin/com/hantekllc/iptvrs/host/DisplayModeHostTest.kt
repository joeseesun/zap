package com.hantekllc.iptvrs.host

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** [DisplayModeHost] on a fake window, display and main thread. */
class DisplayModeHostTest {
    /** The Chromecast's 4K modes, by id: 29.97 Hz is the default. */
    private val m2997 = 1
    private val m5994 = 2
    private val m50 = 3
    private val m60 = 4

    private class FakeScreen : DisplayModeHost.Screen {
        override var displayId: Int? = 0
        var active: Int? = 1
        var modes = setOf(1, 2, 3, 4)
        var never = false

        override fun systemSaysNever(): Boolean = never

        /** Every preference the window was given, in order. */
        val preferred = mutableListOf<Int>()

        override fun activeMode(): Int? = active

        override fun supportedModes(): Set<Int> = modes

        override fun prefer(modeId: Int) {
            preferred += modeId
        }
    }

    private class FakeTimer : DisplayModeHost.Timer {
        val tasks = mutableListOf<Pair<Long, Runnable>>()

        override fun post(
            delayMs: Long,
            task: Runnable,
        ) {
            tasks += delayMs to task
        }

        override fun cancel(task: Runnable) {
            tasks.removeAll { it.second === task }
        }
    }

    private val screen = FakeScreen()
    private val timer = FakeTimer()
    private var now = 1_000L
    private val reports = mutableListOf<DeviceEvent.DisplayMode>()

    private fun host(tv: Boolean = true) =
        DisplayModeHost(screen, tv, { now }, timer, logger = {}).also { it.listener = { r -> reports += r } }

    /** Advances the clock by [ms], running the posted tasks that come due. */
    private fun advance(ms: Long) {
        val end = now + ms
        while (true) {
            val next = timer.tasks.minByOrNull { it.first } ?: break
            val due = now + next.first
            if (due > end) {
                // Shift the remaining delays by the time that passed.
                timer.tasks.replaceAll { (d, t) -> (d - (end - now)) to t }
                break
            }
            timer.tasks.remove(next)
            timer.tasks.replaceAll { (d, t) -> (d - next.first) to t }
            now = due
            next.second.run()
        }
        now = end
    }

    @Test fun aRequestIsPendingUntilTheDisplayShowsTheMode() {
        val h = host()
        h.request(m5994, 1)
        assertEquals(listOf(m5994), screen.preferred)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997)), reports)
        advance(1_000)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
        assertEquals(2, reports.size)
        // Applied and settling: read often until the settling ends, then slowly.
        assertEquals(listOf(DisplayModeHost.POLL_MS), timer.tasks.map { it.first })
    }

    @Test fun theActiveModeIsReportedAppliedAtOnce() {
        val h = host()
        h.request(m2997, 1)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m2997)), reports)
        assertEquals(listOf(DisplayModeHost.POLL_MS), timer.tasks.map { it.first })
    }

    @Test fun offATvEveryRequestIsRejectedAndTheWindowUntouched() {
        val h = host(tv = false)
        h.request(m5994, 1)
        h.request(null, 2)
        assertTrue(screen.preferred.isEmpty())
        assertEquals(
            listOf(
                DeviceEvent.DisplayMode(1, DisplayModeState.REJECTED, m2997),
                DeviceEvent.DisplayMode(2, DisplayModeState.REJECTED, m2997),
            ),
            reports,
        )
    }

    @Test fun anUnlistedModeIsRejectedAndTheHeldOneStays() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        h.request(99, 2)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.REJECTED, m5994), reports.last())
        assertEquals(listOf(m5994), screen.preferred)
    }

    @Test fun modeZeroIsNoModeOfTheDisplay() {
        host().request(0, 1)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.REJECTED, m2997)), reports)
        assertTrue(screen.preferred.isEmpty())
    }

    @Test fun theSystemsNeverHoldsARequestBackButNotAClear() {
        val h = host()
        screen.never = true
        h.request(m5994, 1)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997)), reports)
        assertTrue(screen.preferred.isEmpty())
        h.request(null, 2)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.APPLIED, m2997), reports.last())
    }

    @Test fun neverComesBeforeAnUnlistedModesRefusal() {
        val h = host()
        h.request(m5994, 1)
        screen.never = true
        h.request(99, 2)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.PENDING, m2997), reports.last())
        assertEquals("the earlier vote goes too", listOf(m5994, 0), screen.preferred)
    }

    @Test fun neverHoldsBackEvenWithoutADisplay() {
        val h = host()
        h.request(m5994, 1)
        screen.never = true
        screen.active = null
        h.request(m50, 2)
        assertEquals(DisplayModeState.PENDING, reports.last().state)
        assertEquals(listOf(m5994, 0), screen.preferred)
    }

    @Test fun aHeldModeIsDroppedWhenTheSystemTurnedNeverMeanwhile() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        // Home, the system's settings: Never.
        h.started(false)
        screen.never = true
        screen.active = m2997
        h.started(true)
        assertEquals("the window asks for none", listOf(m5994, 0), screen.preferred)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997), reports.last())
        assertTrue(timer.tasks.isEmpty())
    }

    @Test fun focusFindsNeverToo() {
        val h = host()
        h.request(m5994, 1)
        screen.never = true
        h.focused()
        assertEquals(listOf(m5994, 0), screen.preferred)
        assertEquals(DisplayModeState.PENDING, reports.last().state)
    }

    @Test fun noDisplayIsARejection() {
        screen.active = null
        host().request(m5994, 1)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.REJECTED, null)), reports)
        assertTrue(screen.preferred.isEmpty())
    }

    @Test fun clearingAsksForNoModeAndIsApplied() {
        val h = host()
        h.request(m5994, 1)
        h.request(null, 2)
        assertEquals(listOf(m5994, 0), screen.preferred)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.APPLIED, m2997), reports.last())
        // The pending poll of request 1 stopped: nothing more is reported.
        screen.active = m5994
        advance(5_000)
        assertEquals(2, reports.size)
    }

    @Test fun clearingNeedsNoDisplay() {
        val h = host()
        h.request(m5994, 1)
        // The display went away (an HDMI unplug) during the switch.
        screen.active = null
        h.request(null, 2)
        assertEquals(listOf(m5994, 0), screen.preferred)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.APPLIED, null), reports.last())
        assertTrue(timer.tasks.isEmpty())
    }

    @Test fun aModeLostDuringTheSettlingIsSeenOnceItEnds() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        // The display falls back during the switch and stays there, with
        // no callback after it (Android 16 sends none for a refresh rate).
        screen.active = m2997
        h.displayChanged(0)
        assertEquals(DisplayModeState.APPLIED, reports.last().state)
        advance(DisplayModeHost.SETTLE_MS + DisplayModeHost.HELD_POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997), reports.last())
    }

    @Test fun reassertingTheSameModeGivesItToTheWindowAgain() {
        val h = host()
        h.request(m5994, 1)
        advance(5_000)
        h.request(m5994, 2)
        assertEquals(listOf(m5994, m5994), screen.preferred)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.PENDING, m2997), reports.last())
    }

    @Test fun repeatedAndOlderRequestIdsAreNoRequests() {
        val h = host()
        h.request(m5994, 2)
        h.request(m50, 2)
        h.request(m50, 1)
        assertEquals(listOf(m5994), screen.preferred)
        assertEquals(1, reports.size)
    }

    @Test fun aModeThatDoesNotComeStaysPendingAndIsReadSlowly() {
        val h = host()
        h.request(m5994, 1)
        advance(DisplayModeHost.POLL_LIMIT_MS + 5_000)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997)), reports)
        assertEquals(1, timer.tasks.size)
        assertTrue(timer.tasks.single().first <= DisplayModeHost.HELD_POLL_MS)
        // The policy asserts it again: a new request, polled again.
        h.request(m5994, 2)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.PENDING, m2997), reports.last())
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(2, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun aLateArrivalIsSeenWithoutACallback() {
        val h = host()
        h.request(m5994, 1)
        advance(DisplayModeHost.POLL_LIMIT_MS + 30_000)
        screen.active = m5994
        advance(DisplayModeHost.HELD_POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun passingModesDuringTheSwitchAreNotNews() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        // The switch's own display events: a passing mode, a hotplug.
        screen.active = m60
        h.displayChanged(0)
        screen.active = m5994
        h.displayChanged(0)
        assertEquals(listOf(DisplayModeState.PENDING, DisplayModeState.APPLIED), reports.map { it.state })
    }

    @Test fun aModeLostLaterIsPendingAgainAndAppliedWhenBack() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        advance(DisplayModeHost.SETTLE_MS)
        screen.active = m2997
        h.displayChanged(0)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997), reports.last())
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun anotherDisplaysCallbacksAreIgnored() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        advance(DisplayModeHost.SETTLE_MS)
        screen.active = m2997
        h.displayChanged(7)
        assertEquals(DisplayModeState.APPLIED, reports.last().state)
    }

    @Test fun stoppedNothingIsVerifiedAndTheRequestStaysOnTheWindow() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        advance(DisplayModeHost.SETTLE_MS)
        h.started(false)
        // Home: the system shows its own mode behind the launcher.
        screen.active = m2997
        h.displayChanged(0)
        h.focused()
        advance(60_000)
        assertEquals(2, reports.size)
        assertEquals(listOf(m5994), screen.preferred)
        // Back: the window's request applies again, within the settling.
        h.started(true)
        advance(DisplayModeHost.SETTLE_MS - 1_000)
        screen.active = m5994
        advance(DisplayModeHost.SETTLE_MS)
        // The mode never looked lost to the app.
        assertEquals(2, reports.size)
        assertEquals(listOf(m5994), screen.preferred)
    }

    @Test fun aModeThatDoesNotComeBackAfterAReturnIsPendingOnceSettled() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        h.started(false)
        screen.active = m2997
        h.started(true)
        advance(DisplayModeHost.SETTLE_MS - DisplayModeHost.POLL_MS)
        assertEquals(DisplayModeState.APPLIED, reports.last().state)
        advance(2 * DisplayModeHost.POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997), reports.last())
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun aRequestWhileStoppedIsPendingUntilTheReturn() {
        val h = host()
        h.started(false)
        // The system happens to show that mode: still nothing verified.
        screen.active = m5994
        h.request(m5994, 1)
        assertEquals(listOf(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m5994)), reports)
        assertTrue(timer.tasks.isEmpty())
        h.started(true)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun aNewMountCountsItsRequestsAgain() {
        val h = host()
        h.request(m5994, 7)
        h.attached { reports += it }
        h.request(m50, 1)
        assertEquals(listOf(m5994, m50), screen.preferred)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m2997), reports.last())
    }

    @Test fun aReturnToTheModeStillShownIsNoNews() {
        val h = host()
        h.request(m5994, 1)
        screen.active = m5994
        advance(DisplayModeHost.POLL_MS)
        h.started(false)
        h.started(true)
        assertEquals(2, reports.size)
    }

    @Test fun aPendingModeIsNotPolledWhileStopped() {
        val h = host()
        h.request(m5994, 1)
        h.started(false)
        assertTrue(timer.tasks.isEmpty())
        screen.active = m5994
        h.started(true)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun focusReturningVerifiesTheMode() {
        val h = host()
        h.request(m5994, 1)
        advance(DisplayModeHost.POLL_LIMIT_MS + 1)
        // A display that never told anyone: the focus check finds it.
        screen.active = m5994
        h.focused()
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.APPLIED, m5994), reports.last())
    }

    @Test fun debugRequestsAreNeverReported() {
        val h = host()
        h.debugRequest(m50)
        screen.active = m50
        advance(DisplayModeHost.POLL_MS)
        h.debugRequest(null)
        assertTrue(reports.isEmpty())
        assertEquals(listOf(m50, 0), screen.preferred)
        // The app's next request is still taken.
        h.request(m5994, 1)
        assertEquals(DeviceEvent.DisplayMode(1, DisplayModeState.PENDING, m50), reports.last())
    }

    @Test fun destroyingClearsTheWindowAndEndsReporting() {
        val h = host()
        h.request(m5994, 1)
        h.destroy()
        assertEquals(listOf(m5994, 0), screen.preferred)
        assertTrue(timer.tasks.isEmpty())
        h.request(m50, 2)
        assertEquals(1, reports.size)
    }

    @Test fun destroyingWithNothingHeldLeavesTheWindowAlone() {
        host().destroy()
        assertTrue(screen.preferred.isEmpty())
    }
}
