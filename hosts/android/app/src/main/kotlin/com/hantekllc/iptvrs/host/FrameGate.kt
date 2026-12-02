package com.hantekllc.iptvrs.host

import kotlin.math.abs

/**
 * Decides whether a video frame Media3 is about to release to the surface
 * goes out, or is skipped because the frame before it already targets the
 * same vsync ([PacedVideoRenderer]). Pure: the renderer hands it each
 * release target, the wall clock and the display's vsync period.
 *
 * Media3 snaps each release target to a vsync. When the stream is faster
 * than the display (59.94 or 50 fps on a 29.97 Hz output), two frames can
 * snap to the same vsync, yet differ by microseconds because Media3
 * resamples the vsync anchor; its own check skips only an *identical*
 * target, so both frames reach the surface and the compositor drops one.
 * Plan 5.4's rule is to skip a frame whose target lies within a quarter of
 * a vsync period of the last admitted one, either side, with evidence that
 * Media3 snaps. Targets Media3 snapped to the same vsync differ by
 * microseconds, and targets for different vsyncs are at least one period
 * apart, so the window's width does not matter for snapped targets. What
 * matters is the evidence. Here it is a trusted period
 * ([MIN_PERIOD_NS]–[MAX_PERIOD_NS]), recent targets on that period's
 * lattice ([isSnapping]), the frame's target and the last admitted one
 * each on the lattice of the target before it, and the frame's target on
 * the lattice relative to the last admitted one, that is within [LATTICE_TOLERANCE_NS]
 * (0.5 ms) of it. So the gate skips exactly the frames
 * within that tolerance while Media3 snaps: a window narrower than the
 * quarter period, which never skips a frame the plan's window would keep.
 * Without the evidence the gate degrades to the stock rule and skips only
 * an identical target, so a distinct target Media3 could not snap is
 * never skipped, however close it is. Example: after a pause Media3 has no
 * vsync sample; an unsnapped 120 fps frame 8.3 ms after the last is
 * released even though recent history says Media3 snapped.
 * Either way the gate is the one owner of duplicate suppression: the
 * renderer turns Media3's own identical-time skip off.
 *
 * Fail-open: the first frame after [reset] is admitted; a release Media3
 * forces ([markForced], cleared by [onProcessed]) is admitted and still
 * moves the marker; a frame is admitted when nothing was for two periods
 * of wall-clock time.
 */
internal class FrameGate {
    companion object {
        /** A period outside this range is not trusted (250–20 Hz). */
        const val MIN_PERIOD_NS = 4_000_000L
        const val MAX_PERIOD_NS = 50_000_000L

        /** A change of the period larger than this share resets the gate. */
        const val MATERIAL_CHANGE = 0.02

        /** Recent target intervals kept as evidence of snapping. */
        const val LATTICE_HISTORY = 16

        /** Intervals needed before the evidence counts. */
        const val LATTICE_MIN = 8

        /**
         * How far from a whole number of periods an interval between two
         * snapped targets may be: Media3's anchor resampling moves a target
         * by microseconds, and Media3's period (from the refresh rate) may
         * differ slightly from this one. Two distinct frames closer than
         * this (over 2000 fps) could be taken for one.
         */
        const val LATTICE_TOLERANCE_NS = 500_000L

        /** Off-lattice intervals tolerated among the recent ones. */
        const val LATTICE_MAX_OFF = 1

        private const val NONE = Long.MIN_VALUE
    }

    /** The vsync period in ns; 0 while unknown. */
    var periodNs = 0L
        private set

    /** The last admitted target, or [NONE] after a reset. */
    private var markerNs = NONE

    /** The marker was on the lattice of the target before it (Media3 snapped it). */
    private var markerOnLattice = false

    /** The wall clock when a frame was last admitted. */
    private var admittedAtNs = NONE

    /** The previous snapped target, for the lattice evidence. */
    private var previousNs = NONE

    /** Media3 forces the frame being processed. */
    private var forced = false

    private val lattice = BooleanArray(LATTICE_HISTORY)
    private var latticeCount = 0
    private var latticeNext = 0

    /** Frames admitted, skipped, and admitted because Media3 forced them. */
    var admitted = 0L
        private set
    var skipped = 0L
        private set
    var forcedCount = 0L
        private set

    /** Target intervals seen and those off the lattice (`PatinaVideo` diagnostics). */
    var intervals = 0L
        private set
    var offLattice = 0L
        private set

    /** Frames skipped as same-vsync near-duplicates, not by the stock rule. */
    var snappedDecisions = 0L
        private set

    /** The largest distance from the marker of a frame skipped that way (Phase 0b checks it). */
    var maxSkippedDeltaNs = 0L
        private set

    /**
     * The vsync period now. A material change ([MATERIAL_CHANGE]) resets
     * the gate and its lattice evidence; a smaller refinement is taken as
     * it is. A non-positive period is unknown.
     */
    fun setPeriod(ns: Long) {
        val next = ns.coerceAtLeast(0L)
        if (next == periodNs) return
        val material = periodNs == 0L || next == 0L || abs(next - periodNs) > periodNs * MATERIAL_CHANGE
        periodNs = next
        if (material) {
            reset()
            latticeCount = 0
            latticeNext = 0
        }
    }

    /**
     * A position reset, a new stream, a new surface or a new renderer
     * session: the next frame is admitted. The lattice evidence is kept
     * (it describes Media3's snapping, which goes on), but no interval
     * spans the reset.
     */
    fun reset() {
        markerNs = NONE
        markerOnLattice = false
        admittedAtNs = NONE
        previousNs = NONE
        forced = false
    }

    /** Media3 forces the next release (`shouldForceRenderOutputBuffer` said so). */
    fun markForced() {
        forced = true
    }

    /** The frame was processed: a forced flag left from it is cleared. */
    fun onProcessed() {
        forced = false
    }

    /** The period can be trusted for the same-vsync rule. */
    val trustedPeriod: Boolean get() = periodNs in MIN_PERIOD_NS..MAX_PERIOD_NS

    /** Recent targets are on the vsync lattice: Media3 snaps them. */
    val isSnapping: Boolean
        get() {
            if (!trustedPeriod || latticeCount < LATTICE_MIN) return false
            var off = 0
            for (i in 0 until latticeCount) if (!lattice[i]) off++
            return off <= LATTICE_MAX_OFF
        }

    /** Whether the interval [deltaNs] between two targets is a whole number of periods. */
    private fun onLattice(deltaNs: Long): Boolean {
        val period = periodNs
        if (period <= 0L) return false
        val rest = Math.floorMod(deltaNs, period)
        val distance = minOf(rest, period - rest)
        return distance <= LATTICE_TOLERANCE_NS
    }

    private fun recordInterval(deltaNs: Long): Boolean {
        val on = onLattice(deltaNs)
        intervals++
        if (!on) offLattice++
        lattice[latticeNext] = on
        latticeNext = (latticeNext + 1) % LATTICE_HISTORY
        if (latticeCount < LATTICE_HISTORY) latticeCount++
        return on
    }

    /**
     * Whether the frame Media3 releases for [targetNs] (its vsync-snapped
     * release time) goes to the surface, at wall-clock [nowNs]. An admitted
     * frame becomes the marker.
     */
    fun admit(
        targetNs: Long,
        nowNs: Long,
    ): Boolean {
        val isForced = forced
        val first = markerNs == NONE
        // A forced release and the first after a reset go out now, off the
        // lattice: no interval to or from them counts as evidence.
        // Whether this target is on the lattice of the one before it.
        val onPrevious = !isForced && !first && previousNs != NONE && recordInterval(targetNs - previousNs)
        previousNs = if (isForced || first) NONE else targetNs
        val snapping = isSnapping
        val stalled = admittedAtNs != NONE && nowNs - admittedAtNs >= 2 * (if (trustedPeriod) periodNs else MAX_PERIOD_NS)
        val delta = if (first) 0L else targetNs - markerNs
        // Snapped to the marker's vsync: on the lattice relative to it.
        // Snapped to the marker's vsync: on the lattice relative to it, and
        // both it and the marker on the lattice of the targets before them.
        val sameVsync = snapping && markerOnLattice && onPrevious && abs(delta) <= LATTICE_TOLERANCE_NS
        val admit =
            when {
                first || isForced || stalled -> true
                sameVsync -> false
                else -> targetNs != markerNs
            }
        if (!first && !isForced && !stalled && sameVsync) {
            snappedDecisions++
            maxSkippedDeltaNs = maxOf(maxSkippedDeltaNs, abs(delta))
        }
        if (admit) {
            markerNs = targetNs
            markerOnLattice = onPrevious
            admittedAtNs = nowNs
            admitted++
            if (isForced) forcedCount++
        } else {
            skipped++
        }
        return admit
    }
}
