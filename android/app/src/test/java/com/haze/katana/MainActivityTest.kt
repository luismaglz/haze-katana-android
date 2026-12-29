package com.haze.katana

import org.junit.Assert.assertEquals
import org.junit.Test

class MainActivityTest {
    @Test
    fun sanitizeFileNameStripsPathsAndUnsafeChars() {
        assertEquals("Glass Clean.tsl", AndroidFileUtils.sanitizeFileName("Glass Clean.tsl"))
        assertEquals("patch.tsl", AndroidFileUtils.sanitizeFileName("../../evil/patch.tsl"))
        assertEquals("my_ir_1.wav", AndroidFileUtils.sanitizeFileName("my:ir?1.wav"))
        assertEquals("import.tsl", AndroidFileUtils.sanitizeFileName(null))
        assertEquals("import.tsl", AndroidFileUtils.sanitizeFileName(".."))
    }

    @Test
    fun mimeTypeForFileMatchesKnownExtensions() {
        assertEquals("audio/wav", AndroidFileUtils.mimeTypeForFile("loop.WAV"))
        assertEquals("application/json", AndroidFileUtils.mimeTypeForFile("tone.tsl"))
        assertEquals("application/json", AndroidFileUtils.mimeTypeForFile("pack.haze"))
        assertEquals("application/json", AndroidFileUtils.mimeTypeForFile("amp.nam"))
        assertEquals("application/octet-stream", AndroidFileUtils.mimeTypeForFile("readme.bin"))
    }

    @Test
    fun commonMimeTypeUsesSharedTypeWhenAllMatch() {
        assertEquals(
            "application/json",
            AndroidFileUtils.commonMimeType(listOf("Setlist.haze", "Setlist.tsl")),
        )
        assertEquals(
            "*/*",
            AndroidFileUtils.commonMimeType(listOf("Setlist.tsl", "loop.wav")),
        )
    }
}
