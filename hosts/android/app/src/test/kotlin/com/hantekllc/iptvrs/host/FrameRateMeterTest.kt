package com.hantekllc.iptvrs.host

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** [FrameRateMeter]: the rate of streams that declare none, from their timestamps. */
class FrameRateMeterTest {
    private val rates = FrameRateMeter.CANDIDATES.toList()

    /**
     * The presentation time in µs of frame [i] at [fps] on a [timebase]
     * (ticks a second), as a demuxer rounds it and Media3 converts it.
     */
    private fun pts(
        i: Long,
        fps: Double,
        timebase: Long,
    ): Long {
        val ticks = Math.round(i * timebase / fps)
        return ticks * 1_000_000L / timebase
    }

    private fun feed(
        meter: FrameRateMeter,
        fps: Double,
        seconds: Double,
        timebase: Long = 90_000L,
        from: Long = 0L,
    ): Long {
        val frames = (seconds * fps).toLong()
        for (i in from until from + frames) meter.add(pts(i, fps, timebase))
        meter.evaluate()
        return from + frames
    }

    @Test fun everyRateIsExactOnBothTimebases() {
        for (timebase in listOf(90_000L, 1_000L)) {
            for (fps in rates) {
                val meter = FrameRateMeter()
                feed(meter, fps, 6.0, timebase)
                assertEquals("$fps fps on $timebase", fps, meter.exact!!, 1e-9)
            }
        }
    }

    /** 29.97 and 30 (and the other pairs) are told apart, not merged. */
    @Test fun theThousandOverThousandOnePairsAreDistinct() {
        for ((fractional, whole) in listOf(24_000.0 / 1001 to 24.0, 30_000.0 / 1001 to 30.0, 60_000.0 / 1001 to 60.0)) {
            val a = FrameRateMeter()
            feed(a, fractional, 8.0)
            val b = FrameRateMeter()
            feed(b, whole, 8.0)
            assertEquals(fractional, a.exact!!, 1e-9)
            assertEquals(whole, b.exact!!, 1e-9)
            assertEquals("one family", a.family, b.family)
        }
    }

    @Test fun theFamilyComesAfterASecondAndTheExactRateAfterFive() {
        val meter = FrameRateMeter()
        var next = feed(meter, 50.0, 0.8)
        assertNull(meter.family)
        next = feed(meter, 50.0, 0.4, from = next)
        assertEquals(50.0, meter.family!!, 0.0)
        assertNull(meter.exact)
        next = feed(meter, 50.0, 3.0, from = next)
        assertNull("4.2 s", meter.exact)
        feed(meter, 50.0, 1.0, from = next)
        assertEquals(50.0, meter.exact!!, 0.0)
    }

    /**
     * 25 fps with one frame lost in every eleven: one gap per ten
     * intervals, 10%, is exact; one in every ten (11%) is not. The
     * estimate counts inlier time only, so the losses do not lower it.
     */
    @Test fun exactIsAcceptedAtTenPercentGapsAndRefusedAbove() {
        fun lossy(keep: Int): FrameRateMeter {
            val meter = FrameRateMeter()
            var i = 0L
            meter.add(pts(i++, 25.0, 90_000L))
            repeat(16) {
                i++ // lost
                repeat(keep) { meter.add(pts(i++, 25.0, 90_000L)) }
            }
            meter.evaluate()
            return meter
        }
        val atLimit = lossy(10)
        assertEquals(16, atLimit.gaps)
        assertEquals(144, atLimit.inliers)
        assertEquals(25.0, atLimit.exact!!, 0.0)
        val above = lossy(9)
        assertTrue(above.gaps * 10 > above.gaps + above.inliers)
        assertTrue("≥ 5 s of inliers", above.inliers * 40_000L >= FrameRateMeter.EXACT_US)
        assertNull(above.exact)
        assertEquals(25.0, above.estimate!!, 1e-9)
        assertEquals(25.0, above.family!!, 0.0)
    }

    /** A sustained change of rate restarts the window, which then finds the new one. */
    @Test fun aSustainedFiftyToTwentyFiveChangeReacquires() {
        val meter = FrameRateMeter()
        feed(meter, 50.0, 10.0)
        assertEquals(50.0, meter.exact!!, 0.0)
        // 25 fps from 10 s on.
        var i = 0L

        fun at25(seconds: Double) {
            val frames = (seconds * 25).toLong()
            repeat(frames.toInt()) { meter.add(10_000_000L + (i++) * 40_000L) }
            meter.evaluate()
        }
        at25(1.0)
        assertEquals("the family sticks meanwhile", 50.0, meter.family!!, 0.0)
        at25(1.0)
        assertTrue(meter.reacquired > 0)
        assertNull(meter.exact)
        at25(1.5)
        assertEquals(25.0, meter.family!!, 0.0)
        at25(4.0)
        assertEquals(25.0, meter.exact!!, 0.0)
    }

    @Test fun duplicateTimestampsAreNotFrames() {
        val meter = FrameRateMeter()
        for (i in 0L until 200L) {
            val t = pts(i, 25.0, 90_000L)
            assertFalse(meter.add(t))
            if (i > 0) assertTrue("the second of a pair", meter.add(t))
        }
        meter.evaluate()
        assertEquals(199, meter.inliers)
        assertEquals("half the intervals", 199, meter.duplicates)
        assertEquals(25.0, meter.exact!!, 0.0)
        // More duplicates than the rule allows: no exact rate.
        val strict = FrameRateMeter(maxDuplicateShare = 0.1)
        for (i in 0L until 200L) {
            strict.add(pts(i, 25.0, 90_000L))
            strict.add(pts(i, 25.0, 90_000L))
        }
        strict.evaluate()
        assertNull(strict.exact)
        assertEquals(25.0, strict.family!!, 0.0)
    }

    /**
     * A new period of the same source (the live bridge's next item): the
     * interval across it is not measured, and the window stays.
     */
    @Test fun aStreamChangeDropsOnlyTheAnchor() {
        val meter = FrameRateMeter()
        feed(meter, 25.0, 3.0)
        val inliers = meter.inliers
        meter.onStreamChange()
        // Half a second missing across the change.
        for (i in 0L until 75L) meter.add(3_500_000L + i * 40_000L)
        meter.evaluate()
        assertEquals(0, meter.gaps)
        assertEquals(inliers + 74, meter.inliers)
        assertEquals(25.0, meter.exact!!, 0.0)
    }

    @Test fun aResetForgetsEverything() {
        val meter = FrameRateMeter()
        feed(meter, 50.0, 6.0)
        meter.reset()
        assertNull(meter.exact)
        assertNull(meter.family)
        feed(meter, 25.0, 0.5)
        assertNull(meter.family)
    }

    /** Frames out of order are no rate; a jump back in time starts over. */
    @Test fun aJumpBackInTimeEmptiesTheWindow() {
        val meter = FrameRateMeter()
        feed(meter, 25.0, 6.0)
        meter.add(0L)
        meter.evaluate()
        assertNull(meter.exact)
        feed(meter, 25.0, 6.0, from = 1L)
        assertEquals(25.0, meter.exact!!, 0.0)
    }

    /**
     * On a millisecond timebase each lost frame's interval is rounded, so
     * the inlier time is off by up to a millisecond per gap: the meter may
     * then refuse an exact rate, but never names a wrong one.
     */
    @Test fun aLossyMillisecondTimebaseNeverGivesAWrongRate() {
        for (fps in listOf(30_000.0 / 1001, 60_000.0 / 1001, 25.0, 50.0)) {
            val meter = FrameRateMeter()
            var kept = 0
            for (i in 0L until (9 * fps).toLong()) {
                if (i % 11 == 5L) continue
                meter.add(pts(i, fps, 1_000L))
                kept++
            }
            meter.evaluate()
            val exact = meter.exact
            assertTrue("$fps: $exact", exact == null || exact == fps)
        }
    }
}
