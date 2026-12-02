package com.hantekllc.iptvrs.host

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The release path of [PacedVideoRenderer] against a fake codec: which
 * output buffers are actually released to the surface. [Renderer] does
 * what Media3 1.5.1 and 1.11.1 do around the hooks the paced renderer
 * overrides (`releaseFrame`'s identical-time skip when
 * `shouldSkipBuffersWithIdenticalReleaseTime`, a forced release through
 * `shouldForceRenderOutputBuffer`, `onProcessedOutputBuffer` after every
 * buffer) and then exactly what the paced renderer does in each override.
 */
class PacedReleaseTest {
    /** 29.97 Hz. */
    private val period = 33_366_700L

    /** A codec that records what was released: index → rendered at ns, or skipped. */
    private class FakeCodec {
        val released = mutableListOf<Pair<Int, Long?>>()

        fun releaseOutputBuffer(
            index: Int,
            renderAtNs: Long,
        ) {
            released += index to renderAtNs
        }

        fun releaseOutputBuffer(
            index: Int,
            render: Boolean,
        ) {
            check(!render)
            released += index to null
        }

        val rendered get() = released.filter { it.second != null }.map { it.first }
    }

    private inner class Renderer(
        stock: Boolean = false,
        periodNs: Long = period,
    ) {
        val pacing = FramePacing(stock, countPresented = false) { periodNs }
        val codec = FakeCodec()
        private var index = 0
        private var lastFrameReleaseTimeNs = Long.MIN_VALUE

        // Media3's MediaCodecVideoRenderer.releaseFrame (FRAME_RELEASE_SCHEDULED).
        fun scheduled(
            ptsUs: Long,
            releaseNs: Long,
            nowNs: Long = releaseNs,
        ): Int {
            val i = index++
            if (pacing.stock && releaseNs == lastFrameReleaseTimeNs) {
                codec.releaseOutputBuffer(i, false)
            } else {
                renderOutputBufferV21(i, ptsUs, releaseNs, nowNs)
            }
            lastFrameReleaseTimeNs = releaseNs
            processed(ptsUs)
            return i
        }

        // FRAME_RELEASE_IMMEDIATELY for a first frame (firstFrameState): no force hook.
        fun immediate(
            ptsUs: Long,
            nowNs: Long,
        ): Int {
            val i = index++
            renderOutputBufferV21(i, ptsUs, nowNs, nowNs)
            processed(ptsUs)
            return i
        }

        // MediaCodecRenderer.onProcessedOutputBuffer: for the last buffer of
        // a stream period it calls onProcessedStreamChange from inside, after
        // the paced renderer counted the buffer.
        var periodEndsAfterUs = Long.MAX_VALUE

        private fun processed(ptsUs: Long) {
            pacing.onProcessed(ptsUs)
            if (ptsUs >= periodEndsAfterUs) {
                periodEndsAfterUs = Long.MAX_VALUE
                pacing.onStreamChange()
            }
        }

        // FRAME_RELEASE_IMMEDIATELY after shouldForceRenderOutputBuffer said so.
        fun forced(
            ptsUs: Long,
            nowNs: Long,
        ): Int {
            val i = index++
            pacing.markForced()
            renderOutputBufferV21(i, ptsUs, nowNs, nowNs)
            processed(ptsUs)
            return i
        }

        // PacedVideoRenderer.renderOutputBufferV21.
        private fun renderOutputBufferV21(
            i: Int,
            ptsUs: Long,
            releaseNs: Long,
            nowNs: Long,
        ) {
            if (pacing.admit(releaseNs, nowNs)) {
                codec.releaseOutputBuffer(i, releaseNs)
                pacing.onReleased(ptsUs)
            } else {
                codec.releaseOutputBuffer(i, false)
            }
        }

        fun enable() = pacing.onPositionReset()

        fun seek() = pacing.onPositionReset()

        fun newSurface() = pacing.onOutputChanged()

        fun nextItem() = pacing.onStreamChange()

        /** Frames on the 29.97 Hz lattice, one a vsync, as Media3 snaps a steady stream. */
        fun warm(
            from: Long,
            frames: Int = FrameGate.LATTICE_MIN + 2,
        ): Long {
            var t = from
            repeat(frames) {
                scheduled(t / 1000, t)
                t += period
            }
            return t
        }
    }

    @Test fun aVetoedTargetIsReleasedAgainAfterAReset() {
        val r = Renderer()
        r.enable()
        val a = r.warm(1_000_000_000L)
        val admitted = r.scheduled(a / 1000, a)
        val vetoed = r.scheduled(a / 1000 + 1, a + 1_000)
        r.seek()
        val again = r.scheduled(a / 1000, a)
        assertEquals(listOf(true, false, true), listOf(admitted, vetoed, again).map { it in r.codec.rendered })
    }

    @Test fun jitterAroundTheMarkerIsOneRelease() {
        val r = Renderer()
        r.enable()
        val a = r.warm(1_000_000_000L)
        val first = r.scheduled(a / 1000, a + 3_000)
        val late = r.scheduled(a / 1000 + 16_683, a + 5_000)
        val early = r.scheduled(a / 1000 + 33_366, a - 2_000)
        assertEquals(listOf(first), listOf(first, late, early).filter { it in r.codec.rendered })
    }

    /** Media3 could not snap: frames spaced by their duration all go out, as stock. */
    @Test fun unsnappedTargetsAreAllReleased() {
        for (frameNs in listOf(20_000_000L, 16_683_350L, 8_333_333L, 4_000_000L)) {
            val r = Renderer()
            r.enable()
            var t = 1_000_000_000L
            repeat(200) {
                r.scheduled(t / 1000, t)
                t += frameNs
            }
            assertEquals("$frameNs", 200, r.codec.rendered.size)
        }
    }

    @Test fun theFirstFrameAndAForcedOneAreReleased() {
        val r = Renderer()
        r.enable()
        val first = r.immediate(0L, 999_000_000L)
        val a = r.warm(1_000_000_000L)
        r.scheduled(a / 1000, a)
        val forced = r.forced(a / 1000 + 1, a + 2_000)
        val same = r.scheduled(a / 1000 + 2, a + 2_000)
        val near = r.scheduled(a / 1000 + 3, a + 3_000)
        val next = r.scheduled(a / 1000 + 33_366, a + 33_366_700L + 3_000)
        val twin = r.scheduled(a / 1000 + 33_367, a + 33_366_700L + 4_000)
        assertEquals(
            "a forced frame is judged by the stock rule after it",
            listOf(true, true, false, true, true, false),
            listOf(first, forced, same, near, next, twin).map { it in r.codec.rendered },
        )
    }

    /** A new surface, a seek or the live bridge's next item: the next frame goes out. */
    @Test fun everyResetHookReleasesTheNextFrame() {
        for (reset in listOf<(Renderer) -> Unit>({ it.newSurface() }, { it.seek() }, { it.nextItem() }, { it.enable() })) {
            val r = Renderer()
            r.enable()
            val a = r.warm(1_000_000_000L)
            r.scheduled(a / 1000, a)
            reset(r)
            val next = r.scheduled(a / 1000 + 1, a + 1_000)
            assertEquals(true, next in r.codec.rendered)
        }
    }

    /** 2:1 and 3:5 snapped: one release per distinct vsync; stock releases near-duplicates too. */
    @Test fun snappedCadencesAgainstStock() {
        fun run(
            stock: Boolean,
            fps: Double,
        ): Pair<Int, Int> {
            val r = Renderer(stock)
            r.enable()
            val start = r.warm(1_000_000_000L)
            val before = r.codec.rendered.size
            val vsyncs = mutableSetOf<Long>()
            for (i in 0 until 600) {
                val ideal = start + (i * 1e9 / fps).toLong()
                val k = Math.round((ideal - start).toDouble() / period)
                // Media3 resamples the vsync anchor: microseconds either side.
                val target = start + k * period + if (i % 2 == 0) 1_000L else -1_000L
                vsyncs += k
                r.scheduled(ideal / 1000, target, ideal)
            }
            return (r.codec.rendered.size - before) to vsyncs.size
        }
        for (fps in listOf(60_000.0 / 1001, 50.0)) {
            val (paced, vsyncs) = run(stock = false, fps = fps)
            assertEquals("$fps paced", vsyncs, paced)
            val (stock, _) = run(stock = true, fps = fps)
            assertEquals("$fps stock releases both of a pair", 600, stock)
        }
    }

    /** Stock mode: Media3's identical-time skip, and nothing else. */
    @Test fun stockSkipsOnlyIdenticalTargets() {
        val r = Renderer(stock = true)
        r.enable()
        val a = r.warm(1_000_000_000L)
        val x = r.scheduled(a / 1000, a)
        val same = r.scheduled(a / 1000 + 1, a)
        val near = r.scheduled(a / 1000 + 2, a + 1_000)
        assertEquals(listOf(true, false, true), listOf(x, same, near).map { it in r.codec.rendered })
        assertEquals(0L, r.pacing.snapshot().gateSkips)
    }

    /** With no trusted period the gate keeps the stock rule: only an identical target is held. */
    @Test fun theDegradedRuleIsTheStockOne() {
        val r = Renderer(periodNs = 0L)
        r.enable()
        val a = r.warm(1_000_000_000L)
        val x = r.scheduled(a / 1000, a)
        val same = r.scheduled(a / 1000 + 1, a)
        val near = r.scheduled(a / 1000 + 2, a + 1_000)
        assertEquals(listOf(true, false, true), listOf(x, same, near).map { it in r.codec.rendered })
        assertEquals(1L, r.pacing.snapshot().gateSkips)
    }

    /**
     * The live bridge's next item: Media3 ends the period while processing
     * its last buffer. The interval across the boundary is not measured,
     * and the window is kept, even when the next item's times jump.
     */
    @Test fun theItemTransitionDropsOnlyTheIntervalAcrossIt() {
        val r = Renderer()
        r.enable()
        var t = 1_000_000_000L
        repeat(149) {
            r.scheduled(t / 1000, t)
            t += 40_000_000L
        }
        // The last buffer of the item ends the period.
        r.periodEndsAfterUs = t / 1000
        r.scheduled(t / 1000, t)
        val before = r.pacing.snapshot()
        // The next item starts 2 s later in stream time.
        var u = t + 2_000_000_000L
        repeat(10) {
            r.scheduled(u / 1000, u)
            u += 40_000_000L
        }
        val after = r.pacing.snapshot()
        assertEquals("no gap across the boundary", before.gaps, after.gaps)
        assertEquals(25.0, after.family!!, 0.0)
    }
}
