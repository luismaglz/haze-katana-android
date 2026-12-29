package com.haze.katana

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KatanaUsbAudioBridgeTest {
    @Test
    fun ranksKatanaAboveOtherRolandDevices() {
        assertEquals(0, KatanaUsbAudioBridge.rankAudioDevice(0x0582, "KATANA"))
        assertEquals(0, KatanaUsbAudioBridge.rankAudioDevice(0x0582, "BOSS KATANA-50 MkII"))
        assertEquals(1, KatanaUsbAudioBridge.rankAudioDevice(0x0582, "BOSS GT-1000"))
        assertEquals(2, KatanaUsbAudioBridge.rankAudioDevice(0x0582, "Roland UM-ONE"))
        assertNull(KatanaUsbAudioBridge.rankAudioDevice(0x1234, "KATANA"))
    }
}
