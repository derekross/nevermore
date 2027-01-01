package app.nevermore

import android.content.Context
import android.os.Build
import coil3.ImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import okhttp3.OkHttpClient
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ProxySelector
import java.net.SocketAddress
import java.net.URI
import coil3.SingletonImageLoader
import coil3.gif.AnimatedImageDecoder
import coil3.gif.GifDecoder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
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

    /** What pictures and video are fetched with while your proxy covers everything; null without one. */
    @Volatile
    var web: OkHttpClient? = null
        private set

    /** The app is on screen: no need to notify about what you can see. */
    @Volatile
    var onScreen = false

    /**
     * A number only this app knows, carried by its notifications: the
     * screen opens a note for a tap that has it, not for any app that
     * starts Nevermore with a note's id.
     */
    fun token(context: Context): String {
        val kept = context.applicationContext.getSharedPreferences("private", Context.MODE_PRIVATE)
        kept.getString("token", null)?.let { return it }
        val bytes = ByteArray(16).also { java.security.SecureRandom().nextBytes(it) }
        val made = bytes.joinToString("") { "%02x".format(it) }
        kept.edit().putString("token", made).apply()
        return made
    }

    /** The phone has no network: what's on screen is what was saved. */
    val offline = kotlinx.coroutines.flow.MutableStateFlow(false)

    /** A notification was tapped: the note to open, or "dm:" and a conversation, until a screen takes it. */
    val asked = kotlinx.coroutines.flow.MutableStateFlow<String?>(null)

    /** A Nostr link was opened from another app, until a screen takes it (see LinkActivity). */
    val askedLink = kotlinx.coroutines.flow.MutableStateFlow<String?>(null)

    /** Asked for what's new: relays that aren't connected are tried again now. */
    fun nudge() {
        val running = core ?: return
        CoroutineScope(Dispatchers.Default).launch { runCatching { running.nudge() } }
    }

    /** Back on screen after a while away: connect to the relays afresh. */
    fun wake() {
        val running = core ?: return
        CoroutineScope(Dispatchers.Default).launch { runCatching { running.wake() } }
    }

    /**
     * The app has been off the screen a while (or background work is done
     * and it never was on it): disconnect from the relays until it's back.
     * Not while you're in an audio room or a stream is playing, which carry
     * on with the screen off.
     */
    fun restIfAway() {
        val running = core ?: return
        if (onScreen || Rooms.current != null || Playing.current?.playing == true) return
        CoroutineScope(Dispatchers.Default).launch {
            runCatching { running.rest() }
            // It came back while that was happening.
            if (onScreen) runCatching { running.wake() }
        }
    }

    /** Left the screen (true) or back on it: while away, dead connections aren't remade by themselves. */
    fun away(away: Boolean) {
        val running = core ?: return
        if (away && (Rooms.current != null || Playing.current?.playing == true)) return
        runCatching { running.setAway(away) }
    }

    /** Is the core disconnected on purpose (see `restIfAway`)? */
    fun resting(): Boolean = core?.let { runCatching { it.resting() }.getOrDefault(false) } ?: false

    // Off the main thread: starting loads a large library, asks the phone's
    // keystore for the store's key and opens the encrypted store.
    suspend fun core(context: Context): Mobile = kotlinx.coroutines.withContext(Dispatchers.IO) { start(context) }

    private suspend fun start(context: Context): Mobile = starting.withLock {
        core?.let { return it }
        val app = context.applicationContext
        if (!Native.init(app)) throw Said("Nevermore couldn't set up secure connections on this phone. Close it and open it again; if that doesn't help, reinstall it.")
        val data = File(app.filesDir, "nevermore").apply { mkdirs() }
        // Debug builds can be pointed at a test relay (see MainActivity).
        val relays = if (BuildConfig.DEBUG) listOfNotNull(app.getSharedPreferences("debug", Context.MODE_PRIVATE).getString("relay", null)) else emptyList()
        val started = Mobile.start(data.absolutePath, relays, KeystoreSecrets(app))
        started.setPhoneSigner(signer(app))
        // Your proxy set to "everything": pictures and video, which the phone
        // loads itself, go through it too, with names looked up by the proxy.
        started.proxy().takeIf { it.running == "all" }?.runningAddress?.let { address ->
            val port = address.substringAfterLast(':').toIntOrNull() ?: return@let
            val host = address.substringBeforeLast(':').trim('[', ']')
            val socks = Proxy(Proxy.Type.SOCKS, InetSocketAddress.createUnresolved(host, port))
            web = OkHttpClient.Builder().proxy(socks).build()
            // And anything else of Android's that would open a connection.
            ProxySelector.setDefault(object : ProxySelector() {
                override fun select(uri: URI?) = listOf(socks)
                override fun connectFailed(uri: URI?, address: SocketAddress?, failure: IOException?) {}
            })
        }
        val through = web
        SingletonImageLoader.setSafe { context ->
            ImageLoader.Builder(context).components {
                // GIFs move (pictures otherwise load as still images).
                add(if (Build.VERSION.SDK_INT >= 28) AnimatedImageDecoder.Factory() else GifDecoder.Factory())
                if (through != null) add(OkHttpNetworkFetcherFactory(callFactory = { through }))
                add(FirstFrameKeyer())
                add(FirstFrameFetcher.Factory(through ?: OkHttpClient()))
            }.build()
        }
        core = started
        started
    }

    /** The signer app bridge (the activity attaches itself while it's open). */
    @Synchronized
    fun signer(context: Context): SignerApp = bridge ?: SignerApp(context.applicationContext).also { bridge = it }
}
