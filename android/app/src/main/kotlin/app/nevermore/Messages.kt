package app.nevermore

import android.media.MediaPlayer
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.Chat
import uniffi.nm_mobile.ChatMessage
import uniffi.nm_mobile.Who
import java.io.File

@Composable
private fun Face(who: Who?, size: Int = 44) {
    Box(Modifier.size(size.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
        if (who != null && who.picture.isNotEmpty()) AsyncImage(who.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Text((who?.name ?: "?").take(1).uppercase(), color = Skin.muted)
    }
}

private fun title(chat: Chat) = chat.people.joinToString(", ") { it.name }.ifEmpty { "Notes to yourself" }

/**
 * Your private conversations. Opening this fetches your messages; your
 * signer decrypts each new one. Messages from people outside your network
 * wait under Requests until you answer.
 */
@Composable
fun MessagesScreen() {
    val session = LocalSession.current
    var chats by remember { mutableStateOf<List<Chat>?>(null) }
    var syncing by remember { mutableStateOf(true) }
    var requests by remember { mutableStateOf(false) }
    // New messages are fetched now and then; the list itself re-reads the
    // phone's store, which costs nothing.
    LaunchedEffect(Unit) {
        while (true) {
            syncing = true
            runCatching { session.core.syncMessages() }
            syncing = false
            delay(45_000)
        }
    }
    LaunchedEffect(Unit) {
        while (true) {
            chats = runCatching { session.core.conversations() }.getOrNull() ?: chats
            delay(3000)
        }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { session.back() }) { Text("‹", style = MaterialTheme.typography.headlineSmall, color = Skin.muted) }
            Text("Messages", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            if (syncing) Text("Checking…", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        }
        HorizontalDivider()
        val all = chats ?: emptyList()
        val asked = all.filter { it.request }
        val shown = if (requests) asked else all.filter { !it.request }
        if (asked.isNotEmpty() || requests) {
            Text(
                if (requests) "‹ Back to your conversations" else "Requests · ${asked.size}",
                Modifier.fillMaxWidth().clickable { requests = !requests }.padding(horizontal = 16.dp, vertical = 12.dp),
                color = Skin.link, style = MaterialTheme.typography.labelLarge,
            )
            HorizontalDivider()
        }
        if (chats != null && shown.isEmpty()) {
            Text(
                if (requests) "No requests." else "No conversations yet. Open someone's profile and tap Message to start one.",
                Modifier.padding(16.dp), color = Skin.muted,
            )
        }
        LazyColumn(Modifier.fillMaxSize()) {
            items(shown, key = { it.id }) { chat ->
                Row(
                    Modifier.fillMaxWidth().clickable { session.open(Screen.Chat(chat.id, title(chat))) }.padding(horizontal = 16.dp, vertical = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    Face(chat.people.firstOrNull())
                    Column(Modifier.weight(1f)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(title(chat), Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(age(chat.lastAt), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                        }
                        Text(
                            (if (chat.lastMine) "You: " else "") + chat.lastText.ifEmpty { "Sent a file" },
                            color = if (chat.unread) Skin.text else Skin.muted, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (chat.unread) Box(Modifier.size(9.dp).clip(CircleShape).background(Skin.accent))
                }
            }
        }
    }
}

/** One conversation: the messages, and a box to answer in. */
@Composable
fun ChatScreen(id: String, name: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    var messages by remember { mutableStateOf<List<ChatMessage>>(emptyList()) }
    var text by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val list = rememberLazyListState()
    LaunchedEffect(id) {
        while (true) {
            val now = runCatching { session.core.messages(id, 300u) }.getOrNull()
            if (now != null && now.size != messages.size) {
                messages = now
                if (now.isNotEmpty()) {
                    list.scrollToItem(now.size - 1)
                    session.core.markConversationRead(id, now.last().at)
                }
            }
            delay(2500)
        }
    }
    val send: (suspend () -> Unit) -> Unit = { work ->
        sending = true
        error = ""
        session.scope.launch {
            try {
                work()
                messages = session.core.messages(id, 300u)
                if (messages.isNotEmpty()) list.scrollToItem(messages.size - 1)
            } catch (e: Exception) {
                error = e.said("That message didn't go out")
            }
            sending = false
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) send {
            val mime = context.contentResolver.getType(uri) ?: "image/jpeg"
            val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "jpg"
            val bytes = withContext(Dispatchers.IO) { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } } ?: return@send
            session.core.sendMessageFile(id, bytes, "file.$ext")
        }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { session.back() }) { Text("‹", style = MaterialTheme.typography.headlineSmall, color = Skin.muted) }
            Text(name, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider()
        LazyColumn(Modifier.fillMaxWidth().weight(1f).padding(horizontal = 12.dp), state = list, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(messages, key = { it.id }) { m ->
                Box(Modifier.fillMaxWidth(), contentAlignment = if (m.mine) Alignment.CenterEnd else Alignment.CenterStart) {
                    Column(
                        Modifier.widthIn(max = 300.dp).background(if (m.mine) Skin.raised else Skin.bg).border(1.dp, Skin.line).padding(horizontal = 12.dp, vertical = 8.dp),
                    ) {
                        if (m.fileType.isNotEmpty()) FileMessage(id, m) else Text(m.text, style = MaterialTheme.typography.bodyLarge)
                        Text(age(m.at), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                    }
                }
            }
        }
        if (error.isNotEmpty()) Text(error, Modifier.padding(horizontal = 16.dp), color = Skin.danger, style = MaterialTheme.typography.labelMedium)
        HorizontalDivider()
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(enabled = !sending, onClick = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }) { Text("＋") }
            OutlinedTextField(text, { text = it }, Modifier.weight(1f).heightIn(max = 140.dp), placeholder = { Text("Message") }, enabled = !sending)
            TextButton(enabled = !sending && text.isNotBlank(), onClick = {
                val body = text
                text = ""
                send { session.core.sendMessage(id, body) }
            }) { Text(if (sending) "…" else "Send") }
        }
    }
}

/** A picture, voice message or other file: fetched and decrypted when you ask. */
@Composable
private fun FileMessage(conversation: String, m: ChatMessage) {
    val session = LocalSession.current
    val context = LocalContext.current
    var path by remember(m.id) { mutableStateOf("") }
    var busy by remember(m.id) { mutableStateOf(false) }
    var player by remember(m.id) { mutableStateOf<MediaPlayer?>(null) }
    DisposableEffect(m.id) { onDispose { player?.release() } }
    val image = m.fileType.startsWith("image/")
    val audio = m.fileType.startsWith("audio/")
    if (path.isNotEmpty() && image) {
        AsyncImage(File(path), null, Modifier.widthIn(max = 280.dp).heightIn(max = 360.dp), contentScale = ContentScale.Fit)
        return
    }
    Text(
        when {
            busy -> "Opening…"
            player != null -> "■ Stop"
            image -> "Show picture"
            audio -> "▶ Voice message"
            else -> "File (${m.fileType})"
        },
        Modifier.clickable(enabled = !busy && (image || audio)) {
            if (player != null) {
                player?.release()
                player = null
                return@clickable
            }
            busy = true
            session.scope.launch {
                try {
                    val opened = session.core.openMessageFile(conversation, m.id)
                    if (image) path = opened
                    else player = MediaPlayer().apply {
                        setDataSource(opened)
                        setOnCompletionListener { it.release(); player = null }
                        prepare()
                        start()
                    }
                } catch (e: Exception) {
                    context.say(e.said("Couldn't open that file"))
                }
                busy = false
            }
        },
        color = Skin.link,
    )
}
