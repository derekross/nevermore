package app.nevermore

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.size
import kotlinx.coroutines.launch
import uniffi.nm_mobile.NoteRow

fun Context.say(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

/** Open Android's settings page for this app (where a refused permission is allowed again). */
fun Context.openAppSettings() {
    runCatching {
        startActivity(
            Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.fromParts("package", packageName, null))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }
}

fun Context.copy(text: String, said: String = "Copied") {
    getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Nevermore", text))
    say(said)
}

private val REPORTS = listOf(
    "spam" to "Spam", "impersonation" to "Impersonation", "illegal" to "Illegal", "nudity" to "Nudity",
    "malware" to "Malware", "profanity" to "Hateful or abusive", "other" to "Something else",
)

/** The "⋯" on a note: bookmark, copy, share, mute, report, delete and the rest. */
@Composable
fun NoteMenu(row: NoteRow, refresh: () -> Unit) {
    val session = LocalSession.current
    val context = LocalContext.current
    var open by remember { mutableStateOf(false) }
    var muting by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var reporting by remember { mutableStateOf(false) }
    var json by remember { mutableStateOf("") }
    val mine = row.pubkey == session.account

    // Do it, and say how it went (successes that show by themselves say nothing).
    fun run(done: String, work: suspend () -> Unit) {
        open = false
        session.scope.launch {
            try {
                work()
                if (done.isNotEmpty()) context.say(done)
            } catch (e: Exception) {
                context.say(e.said("That didn't go through"))
            }
        }
    }

    Box {
        Icon(
            Glyph.more,
            modifier = Modifier.clickable {
                open = true
                // Which notes are bookmarked is read once (your signer decrypts the list).
                if (session.bookmarks == null) session.scope.launch { session.bookmarks = runCatching { session.core.bookmarks().toSet() }.getOrNull() }
            }.semantics { contentDescription = "More" }.padding(horizontal = 10.dp, vertical = 2.dp).size(22.dp),
        )
        DropdownMenu(open, { open = false }) {
            val saved = session.bookmarks?.contains(row.id) == true
            DropdownMenuItem(text = { Text(if (saved) "Remove bookmark" else "Bookmark (private)") }, onClick = {
                run(if (saved) "Bookmark removed" else "Bookmarked") {
                    session.core.setBookmarked(row.id, !saved)
                    session.bookmarks = (session.bookmarks ?: emptySet()).let { if (saved) it - row.id else it + row.id }
                }
            })
            DropdownMenuItem(text = { Text("Copy link") }, onClick = { open = false; runCatching { context.copy(session.core.noteLinks(row.id, row.pubkey).nostr) } })
            DropdownMenuItem(text = { Text("Share…") }, onClick = {
                open = false
                runCatching {
                    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, session.core.noteLinks(row.id, row.pubkey).web)
                    context.startActivity(Intent.createChooser(send, null))
                }
            })
            DropdownMenuItem(text = { Text("Copy text") }, onClick = { open = false; context.copy(row.text) })
            HorizontalDivider()
            if (mine) {
                DropdownMenuItem(text = { Text("Delete…", color = Skin.danger) }, onClick = { open = false; deleting = true })
            } else {
                DropdownMenuItem(text = { Text("Mute ${row.author}", color = Skin.danger) }, onClick = { open = false; muting = true })
                DropdownMenuItem(text = { Text("Report…", color = Skin.danger) }, onClick = { open = false; reporting = true })
            }
            DropdownMenuItem(text = { Text("Mute this thread", color = Skin.danger) }, onClick = { run("Thread muted") { session.core.setMuted("thread", row.id, true); refresh() } })
            HorizontalDivider()
            DropdownMenuItem(text = { Text("Show JSON") }, onClick = { run("") { json = session.core.noteJson(row.id) } })
            DropdownMenuItem(text = { Text("Broadcast to my relays") }, onClick = { run("") { context.say(session.core.broadcast(row.id)) } })
        }
    }

    if (muting) {
        AlertDialog(
            onDismissRequest = { muting = false },
            title = { Text("Mute ${row.author}?") },
            text = { Text("Their notes, replies and notifications are hidden everywhere in Nevermore. You can unmute them in Settings › Muted.") },
            confirmButton = { TextButton(onClick = { muting = false; run("Muted ${row.author}") { session.core.setMuted("person", row.pubkey, true); refresh() } }) { Text("Mute", color = Skin.danger) } },
            dismissButton = { TextButton(onClick = { muting = false }) { Text("Cancel") } },
        )
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text("Delete this post?") },
            text = { Text("Nevermore asks your relays to delete it. Most do, but copies elsewhere can't be taken back.") },
            confirmButton = { TextButton(onClick = { deleting = false; run("Asked your relays to delete it") { session.core.deleteOwn(row.id); refresh() } }) { Text("Delete", color = Skin.danger) } },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Keep") } },
        )
    }
    if (reporting) {
        var kind by remember { mutableStateOf("spam") }
        var reason by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { reporting = false },
            title = { Text("Report ${row.author}") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("Reports are public: relays and other people's apps can act on them.", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                    for ((key, label) in REPORTS) {
                        Text(label, Modifier.clickable { kind = key }.padding(vertical = 6.dp), color = if (kind == key) Skin.link else Skin.text)
                    }
                    OutlinedTextField(reason, { reason = it.take(300) }, label = { Text("Anything to add (optional)") }, keyboardOptions = Prose)
                }
            },
            confirmButton = { TextButton(onClick = { reporting = false; run("Reported") { session.core.report(row.pubkey, row.id, kind, reason.trim()) } }) { Text("Report", color = Skin.danger) } },
            dismissButton = { TextButton(onClick = { reporting = false }) { Text("Cancel") } },
        )
    }
    if (json.isNotEmpty()) {
        AlertDialog(
            onDismissRequest = { json = "" },
            text = {
                Text(json, Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState()), fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.labelSmall)
            },
            confirmButton = { TextButton(onClick = { context.copy(json); json = "" }) { Text("Copy") } },
            dismissButton = { TextButton(onClick = { json = "" }) { Text("Close") } },
        )
    }
}
