package com.hantekllc.iptvrs.host

import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.ConnectivityManager
import java.util.Locale

/** Network cost for multiview, and device context shared with casting. */
internal object CaptureLimits {
    fun metered(context: Context): Boolean? =
        try {
            context.getSystemService(ConnectivityManager::class.java)?.isActiveNetworkMetered
        } catch (_: RuntimeException) {
            null
        }

    fun report(context: Context): Map<String, Any> =
        buildMap { metered(context)?.let { put("metered", it) } }

    fun tv(context: Context): Boolean =
        DeviceSignals.tv(
            context.resources.configuration.uiMode,
            context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK),
        )

    /** Casting notifications use the interface language saved by earlier versions. */
    fun localized(context: Context): Context {
        val tag = context.getSharedPreferences("recording-host", Context.MODE_PRIVATE).getString("language", "")
        val configuration = Configuration(context.resources.configuration)
        if (!tag.isNullOrEmpty()) configuration.setLocale(Locale.forLanguageTag(tag))
        return context.createConfigurationContext(configuration)
    }
}
