package app.nevermore

import android.content.Context
import android.os.Build
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.gif.AnimatedImageDecoder
import coil3.gif.GifDecoder
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import uniffi.nm_mobile.Mobile
import java.io.File

/**
 * The Rust core, started once per process: the app on screen and the
 * background notification check share it.
 */
object Engine {
    private val starting = Mutex()
    private var core: Mobile? = null

    private var bridge: SignerApp? = null

    /** The app is on screen: no need to notify about what you can see. */
    @Volatile
    var onScreen = false

    suspend fun core(context: Context): Mobile = starting.withLock {
        core?.let { return it }
        val app = context.applicationContext
        Native.init(app)
        // GIFs move (pictures otherwise load as still images).
        SingletonImageLoader.setSafe { context ->
            ImageLoader.Builder(context).components {
                add(if (Build.VERSION.SDK_INT >= 28) AnimatedImageDecoder.Factory() else GifDecoder.Factory())
            }.build()
        }
        val data = File(app.filesDir, "nevermore").apply { mkdirs() }
        // Debug builds can be pointed at a test relay (see MainActivity).
        val relays = listOfNotNull(app.getSharedPreferences("debug", Context.MODE_PRIVATE).getString("relay", null))
        val started = Mobile.start(data.absolutePath, relays, KeystoreSecrets(app))
        started.setPhoneSigner(signer(app))
        core = started
        started
    }

    /** The signer app bridge (the activity attaches itself while it's open). */
    @Synchronized
    fun signer(context: Context): SignerApp = bridge ?: SignerApp(context.applicationContext).also { bridge = it }
}
