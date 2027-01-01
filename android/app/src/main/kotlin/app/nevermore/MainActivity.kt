package app.nevermore

import android.content.Intent
import android.Manifest
import android.os.Build
import android.os.SystemClock
import android.os.Bundle
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.key
import android.widget.Toast
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.Mobile

class MainActivity : ComponentActivity() {
    private val askToNotify = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    /** Leaving the app while something plays: keep it in a small window (Android 11 and older; newer ones do it themselves). */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        val playing = Playing.current?.takeIf { it.playing } ?: return
        if (android.os.Build.VERSION.SDK_INT < 31) runCatching {
            enterPictureInPictureMode(android.app.PictureInPictureParams.Builder().setAspectRatio(playing.ratio).build())
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        addOnPictureInPictureModeChangedListener { Playing.current?.small = it.isInPictureInPictureMode }
        enableEdgeToEdge()
        Skin.load(this)
        val signer = Engine.signer(this).also { it.attach(this) }
        // Debug builds only: point at a test relay and sign in from the
        // command line (am start … -e relay <url> -e bunker <link>).
        val debug = BuildConfig.DEBUG
        if (debug) {
            intent.getStringExtra("relay")?.let {
                getSharedPreferences("debug", MODE_PRIVATE).edit().putString("relay", it).commit()
            }
        }
        val link = intent.getStringExtra("bunker").takeIf { debug } ?: ""
        // Debug: am start … --ez check true runs the background check now.
        if (debug && intent.getBooleanExtra("check", false)) NotifyWorker.checkNow(applicationContext)
        asked(intent)
        watchNetwork()
        // Recordings from a composer that was left (or an app that was
        // closed) mid-way: nothing refers to them at a fresh start.
        if (savedInstanceState == null) {
            Thread {
                runCatching { cacheDir.listFiles { f -> (f.name.startsWith("voice-") && f.name.endsWith(".m4a")) || f.name.startsWith("keyboard-") }?.forEach { it.delete() } }
            }.start()
        }
        setContent {
            // Android 12 and newer shrink the app by themselves when you leave
            // it, if told to: only while a video or stream plays. Said here,
            // which is always on screen, so it's also taken back: a screen
            // that turned it on and closed left it on for the whole app.
            val now = Playing.current
            val plays = now?.playing == true
            val ratio = now?.ratio
            LaunchedEffect(plays, ratio) {
                if (Build.VERSION.SDK_INT >= 31) runCatching {
                    setPictureInPictureParams(
                        android.app.PictureInPictureParams.Builder().setAutoEnterEnabled(plays).apply { if (ratio != null) setAspectRatio(ratio) }.build(),
                    )
                }
            }
            NevermoreTheme {
                InSmallWindow(now) {
                  Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    App(signer, link, onSignedIn = {
                        NotifyWorker.schedule(applicationContext)
                        // Asked once, after saying what for (see NotifyAsk).
                        wantsNotifyAsk.value = Build.VERSION.SDK_INT >= 33 &&
                            androidx.core.content.ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED &&
                            !getSharedPreferences("private", MODE_PRIVATE).getBoolean("asked-notify", false)
                    })
                    val asking by wantsNotifyAsk
                    if (asking) {
                        val answered = { getSharedPreferences("private", MODE_PRIVATE).edit().putBoolean("asked-notify", true).apply(); wantsNotifyAsk.value = false }
                        androidx.compose.material3.AlertDialog(
                            onDismissRequest = answered,
                            title = { Text("Notifications?") },
                            text = { Text("Nevermore can tell you about replies, mentions, zaps and messages. You choose which in Settings › Notifications.") },
                            confirmButton = { androidx.compose.material3.TextButton(onClick = { answered(); askToNotify.launch(Manifest.permission.POST_NOTIFICATIONS) }) { Text("Turn on") } },
                            dismissButton = { androidx.compose.material3.TextButton(onClick = answered) { Text("Not now") } },
                        )
                    }
                  }
                }
            }
        }
    }

    private val wantsNotifyAsk = androidx.compose.runtime.mutableStateOf(false)

    /** Tapping a notification while the app is open arrives here. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        asked(intent)
    }

    /** The note a tapped notification is about, for the screens to open. */
    private fun asked(intent: Intent?) {
        val id = intent?.getStringExtra(NotifyWorker.OPEN) ?: return
        // Once: turning the phone shouldn't open it again.
        intent.removeExtra(NotifyWorker.OPEN)
        // From one of our own notifications, not another app's intent.
        if (intent.getStringExtra("token") != Engine.token(this)) return
        val note = id.length == 64 && id.all { it in "0123456789abcdef" }
        val messages = id.startsWith("dm:") && id.drop(3).all { it in "0123456789abcdef," }
        if (note || messages) Engine.asked.value = id
    }

    /** Wi-Fi to mobile data and back: the old connections are dead, so make new ones. */
    private fun watchNetwork() {
        val manager = getSystemService(android.net.ConnectivityManager::class.java) ?: return
        runCatching {
            manager.registerDefaultNetworkCallback(object : android.net.ConnectivityManager.NetworkCallback() {
                private var current: android.net.Network? = null
                override fun onAvailable(network: android.net.Network) {
                    val changed = current != null && current != network
                    val back = current == null && lost
                    current = network
                    lost = false
                    Engine.offline.value = false
                    if (changed || back) { if (Engine.onScreen) Engine.wake() else networkChanged = true }
                }
                override fun onLost(network: android.net.Network) {
                    if (current == network) { current = null; lost = true; Engine.offline.value = true }
                }
                private var lost = false
            }.also { network = it })
        }
    }

    private var network: android.net.ConnectivityManager.NetworkCallback? = null
    @Volatile private var networkChanged = false

    override fun onResume() {
        super.onResume()
        Engine.onScreen = true
        // Back after a while: the relay connections have died quietly by
        // now, so they're made afresh rather than left to notice in time.
        idle.removeCallbacks(rest)
        Engine.away(false)
        if (Engine.resting() || networkChanged || (leftAt != 0L && SystemClock.elapsedRealtime() - leftAt > 45_000)) Engine.wake()
        networkChanged = false
        leftAt = 0L
    }

    // A minute after leaving the screen the relays are disconnected, until
    // you come back: nothing is fetched for a screen nobody is looking at.
    // (A post just sent has had time to go; rooms and streams are left alone.)
    private val idle = android.os.Handler(android.os.Looper.getMainLooper())
    private val rest = Runnable { Engine.restIfAway() }

    override fun onStop() {
        super.onStop()
        idle.removeCallbacks(rest)
        idle.postDelayed(rest, 60_000)
        Engine.away(true)
    }

    private var leftAt = 0L

    override fun onPause() {
        super.onPause()
        Engine.onScreen = false
        leftAt = SystemClock.elapsedRealtime()
    }

    override fun onDestroy() {
        idle.removeCallbacks(rest)
        network?.let { runCatching { getSystemService(android.net.ConnectivityManager::class.java)?.unregisterNetworkCallback(it) } }
        Engine.signer(this).detach()
        super.onDestroy()
    }
}

private sealed interface Stage {
    data class Starting(val what: String) : Stage
    data class Failed(val why: String) : Stage
    /** `back`: the account to return to if you change your mind (adding another). */
    data class SignedOut(val core: Mobile, val back: String? = null) : Stage
    data class SignedIn(val session: Session) : Stage
}

@Composable
private fun App(signer: SignerApp, givenLink: String, onSignedIn: () -> Unit) {
    val context = LocalContext.current
    var stage by remember { mutableStateOf<Stage>(Stage.Starting("Opening Nevermore…")) }
    val scope = rememberCoroutineScope()
    lateinit var signedIn: (Mobile, String) -> Stage
    signedIn = { core, account ->
        Stage.SignedIn(Session(
            core, account,
            signOut = {
                scope.launch {
                    // The background check stops with the session, and you leave any room.
                    Rooms.leave()
                    NotifyWorker.cancel(context.applicationContext)
                    runCatching { core.signOut() }
                    stage = Stage.SignedOut(core)
                }
            },
            switchTo = { other ->
                scope.launch {
                    Rooms.leave()
                    stage = Stage.Starting("Reaching that account's signer…")
                    stage = try {
                        signedIn(core, core.switchAccount(other))
                    } catch (e: Exception) {
                        Toast.makeText(context, e.said("Couldn't switch accounts"), Toast.LENGTH_LONG).show()
                        // Still on the account you were using.
                        signedIn(core, account)
                    }
                }
            },
            // The sign-in screen, with this account still signed in behind it.
            addAccount = { stage = Stage.SignedOut(core, account) },
        ))
    }

    LaunchedEffect(Unit) {
        stage = try {
            val core = Engine.core(context)
            stage = Stage.Starting("Reaching your signer…")
            // Off the main thread: a core call runs on the thread it's made from.
            val account = withContext(Dispatchers.Default) {
                core.restoreSession() ?: givenLink.takeIf { it.isNotEmpty() }?.let { core.signInWithBunker(it) }
            }
            if (account != null) signedIn(core, account) else Stage.SignedOut(core)
        } catch (e: Exception) {
            Stage.Failed(e.said("Nevermore couldn't start"))
        }
    }

    LaunchedEffect(stage is Stage.SignedIn) { if (stage is Stage.SignedIn) onSignedIn() }

    when (val s = stage) {
        is Stage.Starting -> Centered {
            CircularProgressIndicator()
            Text(s.what, Modifier.padding(top = 16.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        is Stage.Failed -> Centered { Text(s.why, color = MaterialTheme.colorScheme.error) }
        is Stage.SignedOut -> {
            androidx.activity.compose.BackHandler(enabled = s.back != null) { s.back?.let { stage = signedIn(s.core, it) } }
            SignIn(s.core, signer) { account -> stage = signedIn(s.core, account) }
        }
        // A new session (another account) starts its screens afresh.
        is Stage.SignedIn -> key(s.session) { CompositionLocalProvider(LocalSession provides s.session) { Shell() } }
    }
}

@Composable
private fun Centered(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) { content() }
    }
}

@Composable
private fun SignIn(core: Mobile, signer: SignerApp, done: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var link by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var waiting by remember { mutableStateOf<kotlinx.coroutines.Job?>(null) }
    var error by remember { mutableStateOf("") }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        // The link to a remote signer carries a secret: this screen stays out
        // of screenshots, screen recordings and the recent-apps picture.
        KeptPrivate()
        val context = LocalContext.current
        Text("Nevermore", style = MaterialTheme.typography.headlineSmall)
        Text(
            "Sign in with a signer. Your key stays in the signer; Nevermore never sees it.",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (signer.apps().isEmpty()) {
            // Someone new: what a signer is, and where to get one.
            Text(
                "New to Nostr? Your account is a key, and a signer is the app that keeps it and approves what's posted in your name. " +
                    "Install a signer app on this phone (Amber is one), make or import your key there, then come back and sign in with it.",
                color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
            )
            androidx.compose.material3.OutlinedButton(
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    runCatching {
                        context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse("https://github.com/greenart7c3/Amber")))
                    }
                },
            ) { Text("Get a signer app (Amber)") }
            Text("Already have a signer somewhere else? Paste its link:", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        // One button for each signer app on the phone, by name: you choose
        // which app is asked, and that app is the one trusted afterwards.
        val apps = remember { signer.apps() }
        for ((app, name) in apps) {
            Button(
                enabled = !busy,
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    busy = true
                    error = ""
                    waiting = scope.launch {
                        try {
                            // The signer app opens; this waits off the main thread.
                            val account = withContext(Dispatchers.IO) { signer.askForAccount(app) }
                            done(core.signInWithPhoneSigner(account))
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            error = e.said("Sign-in failed")
                            busy = false
                        }
                    }
                },
            ) { Text(if (apps.size == 1) "Sign in with your signer app" else "Sign in with $name") }
        }
        if (apps.isNotEmpty()) Text("Or with a remote signer:", color = MaterialTheme.colorScheme.onSurfaceVariant)
        OutlinedTextField(
            link, { link = it; error = "" }, Modifier.fillMaxWidth(),
            label = { Text("bunker:// link") }, singleLine = true, enabled = !busy,
            // It holds a secret: shown as dots, and not offered to the keyboard's memory.
            visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                keyboardType = androidx.compose.ui.text.input.KeyboardType.Password, autoCorrectEnabled = false,
            ),
        )
        if (error.isNotEmpty()) Text(error, color = MaterialTheme.colorScheme.error)
        Button(
            enabled = !busy && link.isNotBlank(),
            onClick = {
                busy = true
                waiting = scope.launch {
                    try {
                        done(core.signInWithBunker(link.trim()))
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        error = e.said("Sign-in failed")
                        busy = false
                    }
                }
            },
        ) { Text(if (busy) "Signing in…" else "Sign in") }
        if (busy) {
            // A signer can take minutes to answer (it may be waiting for you
            // to approve on another device), or never: there's a way out.
            Text("Waiting for your signer. If it's asking you to approve, answer it there.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
            androidx.compose.material3.TextButton(onClick = { waiting?.cancel(); waiting = null; busy = false }) { Text("Cancel") }
        }
    }
}
