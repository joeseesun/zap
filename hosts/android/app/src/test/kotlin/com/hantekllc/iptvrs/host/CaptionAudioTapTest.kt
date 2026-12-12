package com.hantekllc.iptvrs.host

import androidx.media3.common.C
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

class CaptionAudioTapTest {
    @Test
    fun downmixesAndResamples48kStereoInto16kFrames() {
        val frames = mutableListOf<ByteArray>()
        val tap = PcmResampler16k { frames += it }
        tap.configure(sampleRate = 48_000, channelCount = 2, pcmEncoding = C.ENCODING_PCM_16BIT)

        // 200 ms of 48 kHz stereo PCM (9600 frames) should yield two 100 ms 16 kHz mono frames.
        val inFrames = 9_600
        val buf = ByteBuffer.allocate(inFrames * 4).order(ByteOrder.LITTLE_ENDIAN)
        for (i in 0 until inFrames) {
            buf.putShort(16_384)
            buf.putShort(16_384)
        }
        buf.flip()

        tap.onPcm(buf)

        assertEquals(2, frames.size)
        assertEquals(PcmResampler16k.FRAME_BYTES, frames[0].size)
        assertEquals(PcmResampler16k.FRAME_BYTES, frames[1].size)
        val firstSample =
            ByteBuffer
                .wrap(frames[0])
                .order(ByteOrder.LITTLE_ENDIAN)
                .short
                .toInt()
        assertTrue("expected ~16384 amplitude, got $firstSample", firstSample in 16_000..16_500)
    }

    @Test
    fun ignoresNonPcmPassthroughEncodings() {
        val frames = mutableListOf<ByteArray>()
        val tap = PcmResampler16k { frames += it }
        tap.configure(sampleRate = 48_000, channelCount = 6, pcmEncoding = C.ENCODING_AC3)

        tap.onPcm(ByteBuffer.allocate(4096))

        assertTrue(frames.isEmpty())
    }
}
