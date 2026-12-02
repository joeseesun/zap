package com.hantekllc.iptvrs.host

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import java.io.FileNotFoundException

/**
 * A picked playlist file, read again on refresh (#551). The user picks it
 * through `tv.backup`'s `playlist` operation ([BackupHost]), which keeps a
 * persisted read grant for the document; its URI is the playlist's origin.
 * Rust's `Documents` port opens the origin here on a worker thread and copies
 * the descriptor itself, and gives the grant back once no playlist uses it.
 * Document URIs and exception messages never leave this object.
 */
internal object PlaylistDocuments {
    /** [open]: the document is gone, or the app may no longer read it. */
    const val UNAVAILABLE = -1

    /** [open]: anything else; the host is not attached, a provider failed. */
    const val FAILED = -2

    /** The grants a playlist pick asks the picker for. */
    const val PICK_FLAGS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION

    @Volatile private var application: Context? = null

    @JvmStatic private external fun initialize()

    fun attach(context: Context) {
        application = context.applicationContext
        initialize()
    }

    /** Whether [origin] can name a picked document: a `content://` URI. */
    fun document(origin: String): Boolean {
        val authority = origin.removePrefix("content://")
        return authority.length < origin.length &&
            authority.isNotEmpty() &&
            !authority.startsWith('/') &&
            origin.none { it.isWhitespace() || it.isISOControl() }
    }

    /** What a failure to open a document means for its playlist. */
    fun failure(error: Exception): Int =
        when (error) {
            // Moved or deleted, its provider uninstalled, or an ID the
            // provider no longer knows.
            is FileNotFoundException, is IllegalArgumentException -> UNAVAILABLE
            // The grant was revoked, or never persisted.
            is SecurityException -> UNAVAILABLE
            else -> FAILED
        }

    /**
     * Opens [origin] for reading. A non-negative answer is a file descriptor
     * the caller now owns and closes; otherwise [UNAVAILABLE] or [FAILED].
     * Blocking: a provider may fetch the document first.
     */
    @JvmStatic fun open(origin: String): Int {
        if (!document(origin)) return UNAVAILABLE
        val context = application ?: return FAILED
        return try {
            context.contentResolver.openFileDescriptor(Uri.parse(origin), "r")?.detachFd() ?: UNAVAILABLE
        } catch (error: Exception) {
            failure(error)
        }
    }

    /** Gives back the persisted read grant for [origin]. Best effort. */
    @JvmStatic fun release(origin: String) {
        if (!document(origin)) return
        val context = application ?: return
        releaseGrant(context, Uri.parse(origin))
    }

    /**
     * Every document the app holds a persisted read grant for, one URI per
     * line (URIs never hold a line break), so Rust can give back the ones no
     * playlist uses. Only playlist picks persist grants in this app.
     */
    @JvmStatic fun held(): String {
        val context = application ?: return ""
        return try {
            heldUris(
                context.contentResolver.persistedUriPermissions
                    .filter { it.isReadPermission }
                    .map { it.uri.toString() },
            )
        } catch (_: Exception) {
            ""
        }
    }

    fun heldUris(uris: List<String>): String = uris.filter(::document).joinToString("\n")

    /** Whether the app already holds a persisted read grant for [uri]. */
    fun holdsReadGrant(
        resolver: ContentResolver,
        uri: Uri,
    ): Boolean = resolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission }

    fun releaseGrant(
        context: Context,
        uri: Uri,
    ) {
        try {
            context.contentResolver.releasePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (_: Exception) {
            // Never held, or already released.
        }
    }
}
