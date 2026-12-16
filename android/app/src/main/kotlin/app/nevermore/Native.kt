package app.nevermore

import android.content.Context

/** The one hand-written entry into the Rust core (the rest is generated). */
object Native {
    init {
        System.loadLibrary("nm_mobile")
    }

    /** Give the core the app's context. Call once, before anything else. */
    @JvmStatic
    external fun init(context: Context): Boolean
}

/** What went wrong, in the core's own words. */
fun Throwable.said(fallback: String): String = when (this) {
    is uniffi.nm_mobile.MobileException.Failed -> v1
    else -> message ?: fallback
}
