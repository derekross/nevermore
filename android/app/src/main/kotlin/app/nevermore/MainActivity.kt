package app.nevermore

import android.Manifest
import android.os.Build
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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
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
        setContent {
            NevermoreTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    App(signer, link, onSignedIn = {
                        NotifyWorker.schedule(applicationContext)
                        if (Build.VERSION.SDK_INT >= 33) askToNotify.launch(Manifest.permission.POST_NOTIFICATIONS)
                    })
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        Engine.onScreen = true
    }

    override fun onPause() {
        super.onPause()
        Engine.onScreen = false
    }

    override fun onDestroy() {
        Engine.signer(this).detach()
        super.onDestroy()
    }
}

private sealed interface Stage {
    data class Starting(val what: String) : Stage
    data class Failed(val why: String) : Stage
    data class SignedOut(val core: Mobile) : Stage
    data class SignedIn(val session: Session) : Stage
}

@Composable
private fun App(signer: SignerApp, givenLink: String, onSignedIn: () -> Unit) {
    val context = LocalContext.current
    var stage by remember { mutableStateOf<Stage>(Stage.Starting("Opening Nevermore…")) }
    val scope = rememberCoroutineScope()
    lateinit var signedIn: (Mobile, String) -> Stage
    signedIn = { core, account ->
        Stage.SignedIn(Session(core, account, signOut = {
            scope.launch {
                // The background check stops with the session.
                NotifyWorker.cancel(context.applicationContext)
                runCatching { core.signOut() }
                stage = Stage.SignedOut(core)
            }
        }))
    }

    LaunchedEffect(Unit) {
        stage = try {
            val core = Engine.core(context)
            stage = Stage.Starting("Reaching your signer…")
            val account = core.restoreSession()
                ?: givenLink.takeIf { it.isNotEmpty() }?.let { core.signInWithBunker(it) }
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
        is Stage.SignedOut -> SignIn(s.core, signer) { account -> stage = signedIn(s.core, account) }
        is Stage.SignedIn -> CompositionLocalProvider(LocalSession provides s.session) { Shell() }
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
    var error by remember { mutableStateOf("") }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        Text("Nevermore", style = MaterialTheme.typography.headlineSmall)
        Text(
            "Sign in with a signer. Your key stays in the signer; Nevermore never sees it.",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (signer.installed()) {
            Button(
                enabled = !busy,
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    busy = true
                    error = ""
                    scope.launch {
                        try {
                            // The signer app opens; this waits off the main thread.
                            val account = withContext(Dispatchers.IO) { signer.askForAccount() }
                            done(core.signInWithPhoneSigner(account))
                        } catch (e: Exception) {
                            error = e.said("Sign-in failed")
                            busy = false
                        }
                    }
                },
            ) { Text("Sign in with your signer app") }
            Text("Or with a remote signer:", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        OutlinedTextField(
            link, { link = it; error = "" }, Modifier.fillMaxWidth(),
            label = { Text("bunker:// link") }, singleLine = true, enabled = !busy,
        )
        if (error.isNotEmpty()) Text(error, color = MaterialTheme.colorScheme.error)
        Button(
            enabled = !busy && link.isNotBlank(),
            onClick = {
                busy = true
                scope.launch {
                    try {
                        done(core.signInWithBunker(link.trim()))
                    } catch (e: Exception) {
                        error = e.said("Sign-in failed")
                        busy = false
                    }
                }
            },
        ) { Text(if (busy) "Signing in…" else "Sign in") }
    }
}
