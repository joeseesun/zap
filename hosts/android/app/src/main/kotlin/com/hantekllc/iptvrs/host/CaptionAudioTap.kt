package com.hantekllc.iptvrs.host

import androidx.media3.common.C
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * JNI bridge for live Android TV / tablet audio capture into Rust `iptv-app`
 * (`native_runner.rs`). Zero external `ffmpeg` binary is needed on Android:
 * Media3's decoded PCM is tapped directly from [DelayedAudioSink], downmixed
 * and resampled to 16 kHz mono s16le by [PcmResampler16k], and pushed in
 * 100 ms (3200-byte) frames when captions are active.
 */
internal object CaptionAudioTap {
    @JvmStatic
    external fun isActive(): Boolean

    @JvmStatic
    external fun pushPcm16k(data: ByteArray)
}

/**
 * Downmixes arbitrary Media3 PCM audio buffers to 16 kHz mono s16le and emits
 * fixed 100 ms (3200-byte) chunks. Non-PCM passthrough formats (such as AC-3
 * bitstream offload) are ignored cleanly.
 */
internal class PcmResampler16k(
    private val emit: (ByteArray) -> Unit = CaptionAudioTap::pushPcm16k,
) {
    companion object {
        const val TARGET_RATE = 16_000
        const val FRAME_SAMPLES = 1_600
        const val FRAME_BYTES = FRAME_SAMPLES * 2
    }

    private var sampleRate = 0
    private var channelCount = 0
    private var pcmEncoding = C.ENCODING_INVALID
    private var supported = false

    private var step = 1.0
    private var phase = 0.0
    private var prevSample = 0f
    private var hasPrev = false

    private val outBuf = ByteArray(FRAME_BYTES)
    private var outPos = 0

    fun configure(
        sampleRate: Int,
        channelCount: Int,
        pcmEncoding: Int,
    ) {
        this.sampleRate = sampleRate
        this.channelCount = channelCount
        this.pcmEncoding = pcmEncoding
        this.supported =
            sampleRate > 0 &&
            channelCount > 0 &&
            bytesPerSample(pcmEncoding) > 0
        this.step = if (sampleRate > 0) sampleRate.toDouble() / TARGET_RATE.toDouble() else 1.0
        reset()
    }

    fun reset() {
        phase = 0.0
        prevSample = 0f
        hasPrev = false
        outPos = 0
    }

    fun onPcm(buffer: ByteBuffer) {
        if (!supported) return
        val bps = bytesPerSample(pcmEncoding)
        val frameStride = bps * channelCount
        if (frameStride <= 0) return

        val view = buffer.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        val totalFrames = view.remaining() / frameStride
        if (totalFrames <= 0) return

        val base = view.position()
        val invCh = 1.0f / channelCount.toFloat()

        // Fast linear interpolation from input sample rate to 16 kHz.
        var pos = phase
        while (pos < totalFrames.toDouble()) {
            val idx = pos.toInt()
            val frac = (pos - idx.toDouble()).toFloat()
            val s0 =
                if (idx == 0 && hasPrev && pos < 1.0) {
                    prevSample
                } else {
                    readMonoSample(view, base, idx, frameStride, bps, invCh)
                }
            val s1 =
                if (idx + 1 < totalFrames) {
                    readMonoSample(view, base, idx + 1, frameStride, bps, invCh)
                } else {
                    s0
                }
            val sample = s0 + (s1 - s0) * frac
            val clamped = (sample * 32767.0f).toInt().coerceIn(-32768, 32767)
            outBuf[outPos++] = (clamped and 0xFF).toByte()
            outBuf[outPos++] = ((clamped ushr 8) and 0xFF).toByte()
            if (outPos == FRAME_BYTES) {
                emit(outBuf.copyOf())
                outPos = 0
            }
            pos += step
        }

        prevSample = readMonoSample(view, base, totalFrames - 1, frameStride, bps, invCh)
        hasPrev = true
        phase = pos - totalFrames.toDouble()
    }

    private fun readMonoSample(
        view: ByteBuffer,
        base: Int,
        frameIndex: Int,
        frameStride: Int,
        bps: Int,
        invCh: Float,
    ): Float {
        var acc = 0f
        var offset = base + frameIndex * frameStride
        for (ch in 0 until channelCount) {
            acc +=
                when (pcmEncoding) {
                    C.ENCODING_PCM_16BIT -> view.getShort(offset).toFloat() / 32768.0f
                    C.ENCODING_PCM_FLOAT -> view.getFloat(offset).coerceIn(-1.0f, 1.0f)
                    C.ENCODING_PCM_8BIT -> ((view.get(offset).toInt() and 0xFF) - 128) / 128.0f
                    C.ENCODING_PCM_24BIT -> {
                        val b0 = view.get(offset).toInt() and 0xFF
                        val b1 = view.get(offset + 1).toInt() and 0xFF
                        val b2 = view.get(offset + 2).toInt()
                        ((b2 shl 16) or (b1 shl 8) or b0).toFloat() / 8_388_608.0f
                    }
                    C.ENCODING_PCM_32BIT -> view.getInt(offset).toFloat() / 2_147_483_648.0f
                    else -> 0f
                }
            offset += bps
        }
        return acc * invCh
    }

    private fun bytesPerSample(encoding: Int): Int =
        when (encoding) {
            C.ENCODING_PCM_8BIT -> 1
            C.ENCODING_PCM_16BIT -> 2
            C.ENCODING_PCM_24BIT -> 3
            C.ENCODING_PCM_32BIT, C.ENCODING_PCM_FLOAT -> 4
            else -> 0
        }
}
