package com.haze.katana

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class KatanaMidiBridgeTest {

    @Test
    fun sysExReassemblerHandlesSplitChunks() {
        val got = mutableListOf<ByteArray>()
        val r = SysExReassembler { got.add(it) }
        val full = byteArrayOf(
            0xF0.toByte(), 0x41, 0x00, 0x00, 0x00, 0x00, 0x33, 0x12,
            0x60, 0x00, 0x00, 0x00, 0x42, 0x5E, 0xF7.toByte(),
        )
        r.feed(full, 0, 5)
        assertEquals(0, got.size)
        r.feed(full, 5, 4)
        assertEquals(0, got.size)
        r.feed(full, 9, full.size - 9)
        assertEquals(1, got.size)
        assertArrayEquals(full, got[0])
    }

    @Test
    fun usbMidiCodecRoundTripsSysExLengths() {
        val cases = listOf(
            // 6 bytes (exact multiple of 3 -> CIN 0x04 + CIN 0x07)
            byteArrayOf(0xF0.toByte(), 0x7E, 0x7F, 0x06, 0x01, 0xF7.toByte()),
            // 7 bytes (rem 1 -> CIN 0x05)
            byteArrayOf(0xF0.toByte(), 0x41, 0x00, 0x33, 0x12, 0x01, 0xF7.toByte()),
            // 8 bytes (rem 2 -> CIN 0x06)
            byteArrayOf(0xF0.toByte(), 0x41, 0x00, 0x33, 0x12, 0x01, 0x02, 0xF7.toByte()),
        )
        for (msg in cases) {
            val encoded = UsbMidiCodec.encode(msg)
            assertEquals(0, encoded.size % 4)
            val decoded = mutableListOf<ByteArray>()
            val dec = UsbMidiCodec.Decoder { decoded.add(it) }
            dec.feed(encoded, encoded.size)
            assertEquals(1, decoded.size)
            assertArrayEquals(msg, decoded[0])
        }
    }
}
