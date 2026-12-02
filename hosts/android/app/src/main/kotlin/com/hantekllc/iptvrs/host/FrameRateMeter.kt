package com.hantekllc.iptvrs.host

import kotlin.math.abs

/**
 * Measures a stream's frame rate from the presentation times of the frames
 * its decoder puts out ([PacedVideoRenderer]): live channels often declare
 * none. Pure.
 *
 * The last [WINDOW_US] of intervals between consecutive frames are kept.
 * An interval strictly between 0.5 and 1.5 times the window's median is an
 * *inlier*, zero is a *duplicate*, anything else a *gap* (a lost frame, a
 * discontinuity). The estimate is the inlier count over the sum of the
 * inlier intervals, so lost frames do not lower it.
 *
 * - [family] (the 24/25/30/50/60 class; 24 holds 23.976 and 24, which
 *   the badge would otherwise call 25) is known after [FAMILY_US] of
 *   inliers and sticks: a later estimate replaces it only with another
 *   family, never with none.
 * - [exact] (one of [CANDIDATES]) needs [EXACT_US] of inliers, gaps at
 *   most [MAX_GAP_SHARE] of the intervals between distinct frames
 *   (inliers and gaps; duplicates are judged on their own), duplicates at most
 *   [maxDuplicateShare] of them, and the estimate within [EXACT_TOLERANCE]
 *   of the nearest candidate (the 1000/1001 pairs are 0.1% apart).
 *
 * Reacquire: when fewer than half of the last [REACQUIRE_US] of intervals
 * are inliers of the current median (the rate changed), the window is
 * cleared and fills again. [onStreamChange] drops the previous-frame anchor only (a new
 * period of the same source); [reset] forgets everything (a new source, a
 * position reset).
 */
internal class FrameRateMeter(
    /**
     * The share of duplicate timestamps an exact rate tolerates. Interlaced
     * decoders may put out the same timestamp twice (Phase 0b, Q4).
     */
    private val maxDuplicateShare: Double = 0.5,
) {
    companion object {
        const val WINDOW_US = 10_000_000L
        const val FAMILY_US = 1_000_000L
        const val EXACT_US = 5_000_000L
        const val REACQUIRE_US = 2_000_000L
        const val MAX_GAP_SHARE = 0.10
        const val EXACT_TOLERANCE = 0.0003

        /** The family is the nearest class rate within this share. */
        const val FAMILY_TOLERANCE = 0.04

        /** Re-evaluate at most this often, in stream time. */
        private const val EVALUATE_EVERY_US = 250_000L

        /** At most this many intervals are kept (10 s at 200 fps; a frozen timestamp cannot grow it). */
        const val MAX_INTERVALS = 2_048

        /** Intervals needed in the last [REACQUIRE_US] before reacquiring. */
        private const val REACQUIRE_MIN = 10

        val CANDIDATES =
            doubleArrayOf(24_000.0 / 1001, 24.0, 25.0, 30_000.0 / 1001, 30.0, 50.0, 60_000.0 / 1001, 60.0)
        val FAMILIES = doubleArrayOf(24.0, 25.0, 30.0, 50.0, 60.0)

        private const val NONE = Long.MIN_VALUE
    }

    /** One interval: the frame's time that ends it, and its length. */
    private class Interval(
        val endUs: Long,
        val lengthUs: Long,
    )

    private val window = ArrayDeque<Interval>()
    private val scratch = LongArray(MAX_INTERVALS)
    private var anchorUs = NONE
    private var evaluatedAtUs = NONE

    /** The 24/25/30/50/60 class, once known. */
    var family: Double? = null
        private set

    /** The exact rate, while the window proves one. */
    var exact: Double? = null
        private set

    /** The last estimate (frames per second over inlier time), for diagnostics. */
    var estimate: Double? = null
        private set

    /** The window's make-up at the last evaluation, for diagnostics. */
    var inliers = 0
        private set
    var gaps = 0
        private set
    var duplicates = 0
        private set

    /** The window restarted because the rate changed (diagnostic: kept across [reset]). */
    var reacquired = 0L
        private set

    /**
     * The frame at [ptsUs] came out of the decoder. Whether it repeats the
     * previous frame's time (a duplicate, which no rate counts).
     */
    fun add(ptsUs: Long): Boolean {
        val anchor = anchorUs
        anchorUs = ptsUs
        if (anchor == NONE) return false
        val length = ptsUs - anchor
        if (length < 0L) {
            // A jump back in time: the window starts again from this frame.
            window.clear()
            evaluatedAtUs = NONE
            exact = null
            estimate = null
            return false
        }
        while (window.isNotEmpty() && (window.first().endUs < ptsUs - WINDOW_US || window.size >= MAX_INTERVALS)) {
            window.removeFirst()
        }
        window.addLast(Interval(ptsUs, length))
        if (evaluatedAtUs == NONE || ptsUs - evaluatedAtUs >= EVALUATE_EVERY_US) {
            evaluatedAtUs = ptsUs
            evaluate(ptsUs)
        }
        return length == 0L
    }

    /** A new period of the same source: the next frame starts no interval. */
    fun onStreamChange() {
        anchorUs = NONE
    }

    /** A new source or a position reset: nothing is known. */
    fun reset() {
        window.clear()
        anchorUs = NONE
        evaluatedAtUs = NONE
        family = null
        exact = null
        estimate = null
        inliers = 0
        gaps = 0
        duplicates = 0
    }

    private fun median(): Long? {
        var n = 0
        for (interval in window) if (interval.lengthUs > 0) scratch[n++] = interval.lengthUs
        if (n == 0) return null
        scratch.sort(0, n)
        return scratch[n / 2]
    }

    private fun isInlier(
        length: Long,
        median: Long,
    ) = 2 * length > median && 2 * length < 3 * median

    /** Classifies the window now (also done every [EVALUATE_EVERY_US] of stream time). */
    fun evaluate() {
        if (anchorUs != NONE || window.isNotEmpty()) evaluate(window.lastOrNull()?.endUs ?: anchorUs)
    }

    private fun evaluate(nowUs: Long) {
        val median = median()
        if (median == null) {
            inliers = 0
            duplicates = window.count { it.lengthUs == 0L }
            gaps = window.size - duplicates
            estimate = null
            exact = null
            return
        }
        var recent = 0
        var recentInliers = 0
        var inlierUs = 0L
        var inlierCount = 0
        var gapCount = 0
        var duplicateCount = 0
        for (interval in window) {
            val inlier = isInlier(interval.lengthUs, median)
            when {
                interval.lengthUs == 0L -> duplicateCount++
                inlier -> {
                    inlierCount++
                    inlierUs += interval.lengthUs
                }
                else -> gapCount++
            }
            if (interval.endUs >= nowUs - REACQUIRE_US && interval.lengthUs != 0L) {
                recent++
                if (inlier) recentInliers++
            }
        }
        if (recent >= REACQUIRE_MIN && 2 * recentInliers < recent) {
            // The rate changed: the window starts again (the family stays
            // until the new one is known).
            window.clear()
            reacquired++
            exact = null
            estimate = null
            inliers = 0
            gaps = 0
            duplicates = 0
            return
        }
        inliers = inlierCount
        gaps = gapCount
        duplicates = duplicateCount
        val rate = if (inlierUs > 0) inlierCount * 1_000_000.0 / inlierUs else null
        estimate = rate
        if (rate == null) {
            exact = null
            return
        }
        if (inlierUs >= FAMILY_US) nearest(FAMILIES, rate, FAMILY_TOLERANCE)?.let { family = it }
        val intervals = inlierCount + gapCount
        val all = intervals + duplicateCount
        exact =
            if (inlierUs >= EXACT_US &&
                gapCount <= intervals * MAX_GAP_SHARE &&
                duplicateCount <= all * maxDuplicateShare
            ) {
                nearest(CANDIDATES, rate, EXACT_TOLERANCE)
            } else {
                null
            }
    }

    /** The value of [values] nearest [rate], if within [tolerance] of it. */
    private fun nearest(
        values: DoubleArray,
        rate: Double,
        tolerance: Double,
    ): Double? {
        val best = values.minBy { abs(it - rate) }
        return best.takeIf { abs(it - rate) <= it * tolerance }
    }
}
