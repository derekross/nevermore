package app.nevermore

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Mobile
import uniffi.nm_mobile.Note
import java.io.File

/**
 * TRIAL: proves the Rust core runs on Android. Sign in with a bunker link,
 * then show the Following column. Test runs can pass the link and a relay:
 *   am start -n app.nevermore/.MainActivity -e bunker <link> -e relay <url>
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bunker = intent.getStringExtra("bunker") ?: ""
        val relay = intent.getStringExtra("relay")
        // TRIAL: the database key is in memory only, so start clean each time.
        val data = File(filesDir, "nevermore").apply { deleteRecursively(); mkdirs() }
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    Trial(data.absolutePath, listOfNotNull(relay), bunker)
                }
            }
        }
    }
}

@Composable
fun Trial(dataDir: String, relays: List<String>, givenLink: String) {
    val scope = rememberCoroutineScope()
    var link by remember { mutableStateOf(givenLink) }
    var status by remember { mutableStateOf("Not signed in") }
    var notes by remember { mutableStateOf(listOf<Note>()) }

    suspend fun signIn() {
        try {
            status = "Starting the core…"
            val core = Mobile.start(dataDir, relays)
            status = "Signing in…"
            val account = core.signInWithBunker(link.trim())
            status = "Signed in as ${account.take(8)}… loading"
            notes = core.following(50u)
            status = "Following: ${notes.size} notes, as ${account.take(8)}…"
        } catch (e: Exception) {
            status = "Failed: ${e.message}"
        }
    }

    LaunchedEffect(Unit) { if (givenLink.isNotEmpty()) signIn() }

    Column(Modifier.safeDrawingPadding().padding(12.dp)) {
        Text("Nevermore", style = MaterialTheme.typography.headlineSmall)
        Text(status, style = MaterialTheme.typography.bodySmall)
        if (notes.isEmpty()) {
            OutlinedTextField(link, { link = it }, Modifier.fillMaxWidth(), label = { Text("bunker:// link") })
            Button(onClick = { scope.launch { signIn() } }) { Text("Sign in") }
        }
        LazyColumn {
            items(notes, key = { it.id }) { note ->
                Column(Modifier.padding(vertical = 8.dp)) {
                    Text(note.name, style = MaterialTheme.typography.labelLarge)
                    Text(note.content)
                }
                HorizontalDivider()
            }
        }
    }
}
