package app.nevermore

import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.content.MediaType
import androidx.compose.foundation.content.hasMediaType
import androidx.compose.foundation.content.consume
import androidx.compose.foundation.content.TransferableContent
import androidx.compose.foundation.content.ReceiveContentListener
import androidx.compose.foundation.content.contentReceiver
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.foundation.text.input.TextFieldState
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
import android.content.Context
import android.net.Uri
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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

/** The most a message's file may weigh: it is read whole, encrypted and uploaded. */
const val DM_FILE_LIMIT = 50 * 1024 * 1024

/** A picked file's bytes, or null if it is over `limit`: never more than that is read into memory. */
fun readUpTo(context: Context, uri: Uri, limit: Int): ByteArray? =
    context.contentResolver.openInputStream(uri)?.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val block = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(block)
            if (n < 0) break
            if (out.size() + n > limit) return null
            out.write(block, 0, n)
        }
        out.toByteArray()
    }

/**
 * A text field's words as a `TextFieldState`, read and written the way
 * the screens already do (`var text by …`). The field that can take a
 * picture from the keyboard is the kind that keeps its own state.
 */
class FieldText(val state: TextFieldState) {
    operator fun getValue(owner: Any?, property: kotlin.reflect.KProperty<*>): String = state.text.toString()
    operator fun setValue(owner: Any?, property: kotlin.reflect.KProperty<*>, to: String) {
        if (to != state.text.toString()) state.edit { replace(0, length, to) }
    }
}

/** The same, with where the cursor is (the composer puts "@names" in at it). */
class FieldValue(val state: TextFieldState) {
    operator fun getValue(owner: Any?, property: kotlin.reflect.KProperty<*>): TextFieldValue =
        TextFieldValue(state.text.toString(), state.selection)
    operator fun setValue(owner: Any?, property: kotlin.reflect.KProperty<*>, to: TextFieldValue) {
        state.edit {
            if (to.text != toString()) replace(0, length, to.text)
            selection = androidx.compose.ui.text.TextRange(to.selection.start.coerceIn(0, length), to.selection.end.coerceIn(0, length))
        }
    }
}

/** The biggest picture taken from a keyboard: its GIFs and stickers are a few MB. */
private const val FROM_KEYBOARD_LIMIT = 30 * 1024 * 1024

/**
 * A GIF, sticker or picture the keyboard (or a paste, or a drop) handed to
 * a text field, kept as a file of the app's own: the keyboard only lends
 * what it gives for a moment, and a message waits until you press Send.
 * Null for anything that isn't a picture, or is too big.
 */
private fun keptFromKeyboard(context: Context, uri: Uri): Uri? = runCatching {
    val mime = context.contentResolver.getType(uri) ?: return null
    if (!mime.startsWith("image/")) return null
    val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: return null
    val bytes = readUpTo(context, uri, FROM_KEYBOARD_LIMIT) ?: return null
    val file = java.io.File(context.cacheDir, "keyboard-${System.nanoTime()}.$ext")
    file.writeBytes(bytes)
    Uri.fromFile(file)
}.getOrNull()

/** Done with a file kept from the keyboard (sent, or taken off the message): it goes. */
fun dropKept(uri: Uri?) {
    if (uri?.scheme == "file" && uri.lastPathSegment?.startsWith("keyboard-") == true) runCatching { java.io.File(uri.path!!).delete() }
}

/**
 * This text field takes GIFs, stickers and pictures from the keyboard:
 * each is handed to `got` as a file. Anything else (text) is left to the
 * field.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun Modifier.takesPictures(context: Context, got: (Uri) -> Unit): Modifier = contentReceiver(
    object : ReceiveContentListener {
        override fun onReceive(transferableContent: TransferableContent): TransferableContent? {
            if (!transferableContent.hasMediaType(MediaType.Image)) return transferableContent
            return transferableContent.consume { item ->
                val kept = item.uri?.let { keptFromKeyboard(context, it) }
                if (kept != null) got(kept)
                kept != null
            }
        }
    },
)

/** A picked file ready to send: its bytes and the extension to name it with. */
class Picked(val bytes: ByteArray, val ext: String)

/**
 * A picked photo or video, read for uploading; null if it is over `limit`.
 *
 * The core removes metadata (where and when a photo was taken, the camera)
 * from JPEG, PNG and WebP. A phone's other photo formats (HEIC, HEIF,
 * AVIF) it can't clean, so those become JPEG here, which carries none of
 * it over. Video is sent as it is.
 */
fun pickedFile(context: Context, uri: Uri, limit: Int): Picked? {
    // (A file of our own, kept from the keyboard, says what it is by its name.)
    val mime = context.contentResolver.getType(uri)
        ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(uri.lastPathSegment?.substringAfterLast('.', "")?.lowercase() ?: "")
        ?: "image/jpeg"
    val cleanable = mime in setOf("image/jpeg", "image/png", "image/webp", "image/gif")
    if (mime.startsWith("image/") && !cleanable) {
        val bitmap = if (android.os.Build.VERSION.SDK_INT >= 28) {
            // (Turned the right way up as it's read.)
            android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(context.contentResolver, uri)) { decoder, _, _ ->
                decoder.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
            }
        } else {
            context.contentResolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it) }
        } ?: throw Said("That picture couldn't be read.")
        val out = java.io.ByteArrayOutputStream()
        bitmap.compress(android.graphics.Bitmap.CompressFormat.JPEG, 92, out)
        bitmap.recycle()
        return if (out.size() > limit) null else Picked(out.toByteArray(), "jpg")
    }
    val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "jpg"
    return readUpTo(context, uri, limit)?.let { Picked(it, ext) }
}

@Composable
private fun Face(who: Who?, size: Int = 44) {
    Box(Modifier.size(size.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
        if (who != null && who.picture.isNotEmpty() && (who.media || Skin.strangerMedia)) AsyncImage(who.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Text((who?.name ?: "?").take(1).uppercase(), color = Skin.muted)
    }
}

internal fun title(chat: Chat) = chat.people.joinToString(", ") { it.name }.ifEmpty { "Notes to yourself" }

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
    WhileShown {
        while (true) {
            syncing = true
            runCatching { session.core.syncMessages() }
            syncing = false
            delay(45_000)
        }
    }
    WhileShown {
        while (true) {
            chats = runCatching { session.core.conversations() }.getOrNull() ?: chats
            delay(3000)
        }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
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
    val box = remember { TextFieldState() }
    val words: FieldText = remember { FieldText(box) }
    var text: String by words
    var sending by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val list = rememberLazyListState()
    WhileShown(id) {
        NotifyWorker.clearConversation(context, id)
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
    // A picture or video you picked: it waits here until you press Send.
    var picked by remember { mutableStateOf<Uri?>(null) }
    // What was typed and picked is cleared only once it has gone: a send
    // that fails leaves both where they were.
    val send: () -> Unit = {
        val (body, file) = text.trim() to picked
        sending = true
        error = ""
        session.scope.launch {
            try {
                if (file != null) {
                    val got = withContext(Dispatchers.IO) { pickedFile(context, file, DM_FILE_LIMIT) }
                        ?: throw Said("That file is over ${DM_FILE_LIMIT / (1024 * 1024)} MB: too big to send in a message.")
                    session.core.sendMessageFile(id, got.bytes, "file.${got.ext}")
                    dropKept(file)
                    picked = null
                }
                if (body.isNotEmpty()) {
                    session.core.sendMessage(id, body)
                    text = ""
                }
                messages = session.core.messages(id, 300u)
                if (messages.isNotEmpty()) list.scrollToItem(messages.size - 1)
            } catch (e: IllegalStateException) {
                error = e.message ?: "That message didn't go out"
            } catch (e: Exception) {
                error = e.said("That message didn't go out. It's still here: try Send again.")
            }
            sending = false
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri -> if (uri != null) picked = uri }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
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
        picked?.let { file ->
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                AsyncImage(file, "The picture you picked", Modifier.size(64.dp).clip(RoundedCornerShape(6.dp)), contentScale = ContentScale.Crop)
                Text("Goes with your message when you press Send.", Modifier.weight(1f), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                TextButton(enabled = !sending, onClick = { dropKept(picked); picked = null }) { Text("Remove") }
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(
                enabled = !sending,
                onClick = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
                modifier = Modifier.semantics { contentDescription = "Attach a picture or video" },
            ) { Text("＋") }
            OutlinedTextField(
                box,
                // A GIF or sticker from the keyboard waits here like a picked picture, until you press Send.
                Modifier.weight(1f).heightIn(max = 140.dp).takesPictures(context) { dropKept(picked); picked = it },
                placeholder = { Text("Message") }, enabled = !sending,
                keyboardOptions = Prose, lineLimits = TextFieldLineLimits.MultiLine(1, 5),
            )
            TextButton(enabled = !sending && (text.isNotBlank() || picked != null), onClick = send) { Text(if (sending) "…" else "Send") }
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
