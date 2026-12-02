package com.hantekllc.iptvrs.host

import android.content.Intent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.FileNotFoundException
import java.io.IOException

class PlaylistDocumentsTest {
    @Test fun onlyAContentUriWithAnAuthorityIsADocument() {
        assertTrue(
            PlaylistDocuments.document(
                "content://com.android.externalstorage.documents/document/primary%3ADownload%2Flist.m3u",
            ),
        )
        assertFalse(PlaylistDocuments.document(""))
        assertFalse(PlaylistDocuments.document("content://"))
        assertFalse(PlaylistDocuments.document("content:///document/1"))
        assertFalse(PlaylistDocuments.document("file:///sdcard/Download/list.m3u"))
        assertFalse(PlaylistDocuments.document("/sdcard/Download/list.m3u"))
        assertFalse(PlaylistDocuments.document("content://provider/document/1\n"))
    }

    @Test fun aMissingOrRevokedDocumentIsUnavailable() {
        assertEquals(PlaylistDocuments.UNAVAILABLE, PlaylistDocuments.failure(FileNotFoundException()))
        assertEquals(PlaylistDocuments.UNAVAILABLE, PlaylistDocuments.failure(SecurityException()))
        assertEquals(PlaylistDocuments.UNAVAILABLE, PlaylistDocuments.failure(IllegalArgumentException()))
    }

    @Test fun anyOtherFailureIsNotTheDocumentsFault() {
        assertEquals(PlaylistDocuments.FAILED, PlaylistDocuments.failure(IOException()))
        assertEquals(PlaylistDocuments.FAILED, PlaylistDocuments.failure(IllegalStateException()))
        assertEquals(PlaylistDocuments.FAILED, PlaylistDocuments.failure(RuntimeException()))
    }

    @Test fun thePickAsksForALastingReadGrant() {
        val flags = PlaylistDocuments.PICK_FLAGS
        assertEquals(Intent.FLAG_GRANT_READ_URI_PERMISSION, flags and Intent.FLAG_GRANT_READ_URI_PERMISSION)
        assertEquals(
            Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
            flags and Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
        )
        assertEquals(0, flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    }

    @Test fun heldGrantsAreListedOnePerLineAndOnlyDocuments() {
        assertEquals(
            "content://provider/document/1\ncontent://provider/document/2",
            PlaylistDocuments.heldUris(
                listOf("content://provider/document/1", "file:///sdcard/list.m3u", "content://provider/document/2"),
            ),
        )
        assertEquals("", PlaylistDocuments.heldUris(emptyList()))
    }
}
