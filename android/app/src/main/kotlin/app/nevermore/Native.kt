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

/** Something that went wrong, said in words meant to be read. */
class Said(val words: String) : Exception(words)

/**
 * What went wrong: in the core's words or the app's own, otherwise
 * `fallback`. Anything else's message ("java.net.SocketException: …") is
 * for the log, not for the screen.
 */
fun Throwable.said(fallback: String): String = when (this) {
    is uniffi.nm_mobile.MobileException.Failed -> v1
    is Said -> words
    else -> {
        android.util.Log.w("nevermore", fallback, this)
        fallback
    }
}
