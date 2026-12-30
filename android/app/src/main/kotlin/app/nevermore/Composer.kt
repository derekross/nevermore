package app.nevermore

import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.Attachment
import uniffi.nm_mobile.Draft
import uniffi.nm_mobile.Emoji
import uniffi.nm_mobile.Extras
import uniffi.nm_mobile.Mention
import uniffi.nm_mobile.Pick
import java.text.DateFormat
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** The largest photo or video the phone will read into memory to upload. */
private const val LARGEST_UPLOAD = 100L * 1024 * 1024

/** "@que" being typed just before the cursor, if any. */
private val MENTIONING = Regex("(?:^|\\s)@([^\\s@]{2,30})$")

/**
 * The composer: a note, a reply or a quote, with photos, videos, mentions
 * and a content warning; or (for a new post) a poll or a calendar event.
 * Voice notes, articles and audio rooms aren't on the phone yet.
 */
@Composable
fun Composer(screen: Screen.Write) {
    val session = LocalSession.current
    val context = LocalContext.current
    // What this can be: a reply is text or voice; a quote is text; a new
    // post is any of them. (0 note, 1 poll, 2 event, 3 voice; 4 hands what's typed to the article editor.)
    val tabs = when {
        screen.quote != null -> emptyList()
        screen.to != null -> listOf(0 to "Text", 3 to "Voice")
        else -> listOf(0 to "Note", 1 to "Poll", 2 to "Event", 3 to "Voice", 4 to "Article", 5 to "Room")
    }
    var tab by remember { mutableIntStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }

    // A note.
    val box = remember { TextFieldState(screen.draft?.typed ?: "") }
    val words: FieldValue = remember { FieldValue(box) }
    var text: TextFieldValue by words
    val media = remember { mutableStateListOf<Attachment>() }
    var uploading by remember { mutableIntStateOf(0) }
    var warn by remember { mutableStateOf(screen.draft?.warning != null) }
    var reason by remember { mutableStateOf(screen.draft?.warning ?: "") }
    val picked = remember { mutableStateMapOf<String, String>().apply { screen.draft?.picked?.forEach { put(it.name, it.uri) } } }
    // The draft this is ("" until first saved), and whether an earlier one
    // for the same reply or quote has been looked for yet.
    var draftId by remember { mutableStateOf(screen.draft?.d ?: "") }
    var looked by remember { mutableStateOf(screen.draft != null || (screen.to == null && screen.quote == null)) }
    var others by remember { mutableIntStateOf(0) }
    // Custom emoji picked into the text, proof of work (below zero: the usual).
    val emoji = remember { mutableStateMapOf<String, Emoji>() }
    var mine by remember { mutableStateOf<List<Emoji>>(emptyList()) }
    var pow by remember { mutableIntStateOf(-1) }
    var usualPow by remember { mutableIntStateOf(0) }
    var sheet by remember { mutableStateOf("") }
    var choosingPow by remember { mutableStateOf(false) }
    // A voice note: the recording and how long it is.
    var voice by remember { mutableStateOf<Recording?>(null) }
    LaunchedEffect(Unit) {
        usualPow = runCatching { session.core.usualPow().toInt() }.getOrDefault(0)
        mine = runCatching { session.core.customEmoji() }.getOrDefault(emptyList())
    }
    var suggestions by remember { mutableStateOf<List<Mention>>(emptyList()) }
    // A poll.
    var question by remember { mutableStateOf("") }
    val options = remember { mutableStateListOf("", "") }
    var multiple by remember { mutableStateOf(false) }
    var closes by remember { mutableStateOf<ULong?>(null) }
    // A calendar event.
    var title by remember { mutableStateOf("") }
    var about by remember { mutableStateOf("") }
    var allDay by remember { mutableStateOf(false) }
    var starts by remember { mutableStateOf<Long?>(null) }
    var ends by remember { mutableStateOf<Long?>(null) }
    var where by remember { mutableStateOf("") }

    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }

    val asDraft = {
        Draft(draftId, text.text, picked.map { Pick(it.key, it.value) }, screen.to, screen.quote, if (warn) reason.trim() else null, 0uL)
    }
    // A reply or a quote picks up where you left it; a new note counts the
    // drafts you could go back to.
    LaunchedEffect(Unit) {
        val drafts = runCatching { session.core.noteDrafts() }.getOrDefault(emptyList())
        if (!looked) {
            val earlier = drafts.firstOrNull { d ->
                if (screen.to != null) d.replyTo?.id == screen.to.id && d.quoting == null
                else d.replyTo == null && d.quoting?.id == screen.quote?.id
            }
            if (earlier != null && text.text.isEmpty()) {
                text = TextFieldValue(earlier.typed, TextRange(earlier.typed.length))
                earlier.picked.forEach { picked[it.name] = it.uri }
                warn = earlier.warning != null
                reason = earlier.warning ?: ""
                draftId = earlier.d
            }
            looked = true
        }
        others = drafts.count { it.d != draftId }
    }
    // While you type, it saves on this phone only (no signer request).
    LaunchedEffect(text.text, warn, reason) {
        if (tab == 0 && looked && !busy && text.text.isNotBlank()) {
            delay(1000)
            runCatching { session.core.saveNoteDraft(asDraft()) }.onSuccess { draftId = it.d }
        }
    }
    // Leaving with text keeps it as a draft, with an encrypted copy on your
    // relays for your other devices. Leaving it empty drops the draft.
    // What Close would lose: a poll, an event or a recording isn't kept as
    // a draft (only a note is), so leaving one asks first. "discard": the
    // note's Discard button, which asks too.
    var confirming by remember { mutableStateOf("") }
    val unkept = question.isNotBlank() || options.any { it.isNotBlank() } || title.isNotBlank() || about.isNotBlank() || voice != null
    val leave = {
        // Whichever tab is showing: a note you typed and then left for the
        // Poll tab is still a note worth keeping.
        if (text.text.isNotBlank()) {
            val draft = asDraft()
            session.scope.launch { runCatching { session.core.keepNoteDraft(draft) } }
        } else if (draftId.isNotEmpty()) {
            val d = draftId
            session.scope.launch { runCatching { session.core.deleteNoteDraft(d) } }
        }
        session.back()
    }
    val discard = {
        val d = draftId
        if (d.isNotEmpty()) session.scope.launch { runCatching { session.core.deleteNoteDraft(d) } }
        session.back()
    }
    BackHandler(!busy) { if (unkept) confirming = "leave" else leave() }
    if (confirming.isNotEmpty()) {
        val throwing = confirming == "discard"
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { confirming = "" },
            title = { Text(if (throwing) "Discard this draft?" else "Leave without posting?") },
            text = {
                Text(
                    if (throwing) "What you wrote is deleted, here and on your other devices."
                    else "A poll, an event or a recording isn't kept as a draft: it would be lost." +
                        if (text.text.isNotBlank()) " The note you typed is kept." else "",
                )
            },
            confirmButton = {
                TextButton(onClick = { confirming = ""; if (throwing) discard() else leave() }) { Text(if (throwing) "Discard" else "Leave", color = Skin.danger) }
            },
            dismissButton = { TextButton(onClick = { confirming = "" }) { Text("Keep writing") } },
        )
    }

    // People to suggest for the "@name" being typed.
    val asking = MENTIONING.find(text.text.take(text.selection.end))?.groupValues?.get(1) ?: ""
    LaunchedEffect(asking) {
        if (asking.isEmpty()) {
            suggestions = emptyList()
        } else {
            delay(250)
            suggestions = runCatching { session.core.mentionCandidates(asking) }.getOrDefault(emptyList())
        }
    }

    // Upload a picture or video and attach it (picked, or handed over by the keyboard).
    val attach: (Uri) -> Unit = { uri ->
        run {
            uploading++
            session.scope.launch {
                try {
                    // Stops at the limit: a file's size isn't always known beforehand.
                    val got = withContext(Dispatchers.IO) { pickedFile(context, uri, LARGEST_UPLOAD.toInt()) }
                    if (got == null) error = "That file is too large to upload from the phone (100 MB at most)."
                    else media.add(session.core.upload(got.bytes, "upload.${got.ext}"))
                } catch (e: Exception) {
                    error = e.said("The upload didn't go through")
                } finally {
                    uploading--
                    // (Ours, kept from the keyboard: it has been read.)
                    dropKept(uri)
                }
            }
        }
    }
    LaunchedEffect(Unit) { screen.picture?.let(attach) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(4)) { uris: List<Uri> ->
        for (uri in uris) attach(uri)
    }

    val ready = !busy && uploading == 0 && when (tab) {
        0 -> text.text.isNotBlank() || media.isNotEmpty()
        1 -> question.isNotBlank() && options.count { it.isNotBlank() } >= 2
        2 -> title.isNotBlank() && starts != null
        else -> voice != null
    }
    // A note or a reply goes out behind you: the screen closes as you press
    // Post, and signing and sending carry on. (Waiting here meant watching
    // this screen for as long as your signer and your relays took, fifteen
    // seconds and more just after the phone woke.) If it fails it's kept as
    // a draft and you're told.
    val sendBehind = {
        val typed = text.text
        val names = picked.entries.sortedByDescending { it.key.length }.map { it.key to it.value }
        val (to, quote) = screen.to to screen.quote
        val extra = Extras(if (warn) reason.trim() else null, emoji.values.toList(), pow)
        val attached = media.toList()
        val draft = asDraft()
        val app = context.applicationContext
        session.sending++
        session.back()
        session.scope.launch {
            try {
                // "@Name" goes out as the person's nostr: mention.
                var body = typed
                for ((name, uri) in names) body = body.replace("@$name", uri)
                quote?.let { body = body.trimEnd() + "\n\n" + it.link.ifEmpty { session.core.quoteLink(it.id, it.pubkey) } }
                if (to == null) session.core.post(body, attached, extra) else session.core.reply(to.id, body, attached, extra)
                // Posted: it isn't a draft any more. Not waited for:
                // removing it asks the relays for their copy first,
                // which can take seconds, and the post is already out.
                if (draft.d.isNotEmpty()) session.scope.launch { runCatching { session.core.deleteNoteDraft(draft.d) } }
            } catch (e: Exception) {
                val kept = typed.isNotBlank() && runCatching { session.core.keepNoteDraft(draft) }.isSuccess
                android.widget.Toast.makeText(
                    app, e.said("That didn't post") + if (kept) " It's in your drafts." else "", android.widget.Toast.LENGTH_LONG,
                ).show()
            } finally {
                session.sending--
            }
        }
    }
    val send: () -> Unit = {
        if (tab == 0) sendBehind() else {
        busy = true
        error = ""
        session.scope.launch {
            try {
                when (tab) {
                    0 -> {
                        // "@Name" goes out as the person's nostr: mention.
                        var body = text.text
                        for ((name, uri) in picked.entries.sortedByDescending { it.key.length }) body = body.replace("@$name", uri)
                        screen.quote?.let { body = body.trimEnd() + "\n\n" + it.link.ifEmpty { session.core.quoteLink(it.id, it.pubkey) } }
                        val extra = Extras(if (warn) reason.trim() else null, emoji.values.toList(), pow)
                        val to = screen.to
                        if (to == null) session.core.post(body, media.toList(), extra) else session.core.reply(to.id, body, media.toList(), extra)
                        // Posted: it isn't a draft any more. Not waited for:
                        // removing it asks the relays for their copy first,
                        // which can take seconds, and the post is already out.
                        if (draftId.isNotEmpty()) {
                            val posted = draftId
                            session.scope.launch { runCatching { session.core.deleteNoteDraft(posted) } }
                        }
                    }
                    1 -> session.core.postPoll(question.trim(), options.map { it.trim() }.filter { it.isNotEmpty() }, multiple, closes)
                    3 -> voice?.let { v ->
                        val bytes = withContext(Dispatchers.IO) { v.file.readBytes() }
                        session.core.postVoice(bytes, v.millis.toULong(), screen.to?.id)
                        // The recording isn't kept once it's posted.
                        v.file.delete()
                    }
                    else -> {
                        val day = SimpleDateFormat("yyyy-MM-dd", Locale.US)
                        val at = { ms: Long? -> if (ms == null) "" else if (allDay) day.format(Date(ms)) else "${ms / 1000}" }
                        session.core.postCalendarEvent(title.trim(), about.trim(), allDay, at(starts), at(ends), TimeZone.getDefault().id, where.trim())
                    }
                }
                // Only if this is still the screen on top: you may have left while it was sending.
                if (session.stack.lastOrNull()?.screen === screen) session.back()
            } catch (e: Exception) {
                error = e.said("Couldn't post")
                busy = false
            }
        }
        }
    }

    // Sending waits for your signer, which can take a while (it may be asking
    // you to approve). After a few seconds that is said, and you can leave:
    // the post goes out when it's signed.
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(busy) { slow = false; if (busy) { delay(5000); slow = true } }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (busy && slow) TextButton(onClick = { session.back() }) { Text("Leave it sending", color = Skin.muted) }
            else TextButton(onClick = { if (unkept) confirming = "leave" else leave() }, enabled = !busy) { Text("Close", color = Skin.muted) }
            // Close keeps what you wrote as a draft; this throws it away.
            if (tab == 0 && (text.text.isNotBlank() || draftId.isNotEmpty())) {
                TextButton(onClick = { confirming = "discard" }, enabled = !busy) { Text("Discard", color = Skin.danger) }
            }
            Box(Modifier.weight(1f))
            if (screen.to == null && screen.quote == null && others > 0 && text.text.isBlank()) {
                TextButton(onClick = { sheet = "drafts" }, enabled = !busy) { Text("Drafts · $others") }
            }
            Button(enabled = ready, onClick = send) {
                Text(
                    when {
                        busy -> "Sending…"
                        uploading > 0 -> "Uploading…"
                        tab == 3 -> if (screen.to != null) "Send voice reply" else "Post voice note"
                        screen.to != null -> "Reply"
                        screen.quote != null -> "Post quote"
                        tab == 1 -> "Post poll"
                        tab == 2 -> "Post event"
                        else -> "Post"
                    },
                )
            }
        }
        if (busy && slow) {
            Text(
                "Waiting for your signer. If it's asking you to approve, answer it there. You can leave this screen: it's posted once it's signed.",
                Modifier.padding(horizontal = 16.dp, vertical = 4.dp), color = Skin.muted, style = MaterialTheme.typography.labelMedium,
            )
        }
        if (tabs.isNotEmpty()) {
            PrimaryScrollableTabRow(selectedTabIndex = tabs.indexOfFirst { it.first == tab }.coerceAtLeast(0), containerColor = Skin.bg, divider = {}, edgePadding = 0.dp, minTabWidth = 64.dp) {
                for ((key, name) in tabs) {
                    Tab(tab == key, {
                        if (busy) return@Tab
                        // An article is written in its own editor, starting from what's typed here.
                        when (key) {
                            4 -> { session.back(); session.open(Screen.WriteArticle(body = text.text)) }
                            // A room is started from its own form.
                            5 -> { session.back(); session.open(Screen.NewRoom) }
                            else -> tab = key
                        }
                    }, selectedContentColor = Skin.text, unselectedContentColor = Skin.muted, text = { Text(name) })
                }
            }
        }
        HorizontalDivider()
        if (error.isNotEmpty()) Text(error, Modifier.padding(horizontal = 16.dp, vertical = 8.dp), color = Skin.danger)

        when (tab) {
            0 -> {
                screen.to?.let { to ->
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                        Text("Replying to ${to.author}", color = Skin.muted, fontStyle = FontStyle.Italic, style = MaterialTheme.typography.labelMedium)
                        Text(to.text, color = Skin.muted, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                    }
                    HorizontalDivider()
                }
                OutlinedTextField(
                    box,
                    // A GIF, sticker or picture from the keyboard is uploaded and attached like a picked one.
                    Modifier.fillMaxWidth().weight(1f).padding(12.dp).focusRequester(focus).takesPictures(context) { uri ->
                        if (media.size + uploading < 4) attach(uri) else { dropKept(uri); error = "A post takes four pictures or videos at most." }
                    },
                    placeholder = { Text(if (screen.to != null) "Your reply" else if (screen.quote != null) "Say something about it" else "What's on your mind?") },
                    enabled = !busy,
                    textStyle = MaterialTheme.typography.bodyLarge,
                    keyboardOptions = Prose,
                    lineLimits = TextFieldLineLimits.MultiLine(),
                )
                // Who "@…" might be.
                for (m in suggestions) {
                    Row(
                        Modifier.fillMaxWidth().clickable {
                            val upTo = text.text.take(text.selection.end)
                            val start = upTo.lastIndexOf('@')
                            if (start >= 0) {
                                val before = upTo.take(start) + "@${m.name} "
                                text = TextFieldValue(before + text.text.drop(text.selection.end), TextRange(before.length))
                                picked[m.name] = m.uri
                            }
                            suggestions = emptyList()
                        }.padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Box(Modifier.size(30.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
                            if (m.picture.isNotEmpty() && (m.follow || Skin.strangerMedia)) AsyncImage(m.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                            else Text(m.name.take(1).uppercase(), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                        }
                        Text(m.name, style = MaterialTheme.typography.titleSmall, maxLines = 1)
                        Text(if (m.follow) "following" else m.nip05, color = Skin.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                screen.quote?.let { q ->
                    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp).border(1.dp, Skin.line).padding(10.dp)) {
                        Text(q.author, style = MaterialTheme.typography.labelLarge)
                        Text(q.text, color = Skin.muted, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                    }
                }
                if (media.isNotEmpty() || uploading > 0) {
                    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (a in media) {
                            Box(Modifier.size(84.dp).border(1.dp, Skin.line).clickable(enabled = !busy) { media.remove(a) }, contentAlignment = Alignment.Center) {
                                if (a.mime.startsWith("image/")) AsyncImage(a.url, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                else Text("Video", color = Skin.muted)
                                Icon(Icons.close, Skin.text, 16.dp, modifier = Modifier.align(Alignment.TopEnd).background(Skin.bg).padding(4.dp))
                            }
                        }
                        repeat(uploading) {
                            Box(Modifier.size(84.dp).border(1.dp, Skin.line), contentAlignment = Alignment.Center) { Text("Uploading…", color = Skin.muted, style = MaterialTheme.typography.labelSmall) }
                        }
                    }
                }
                if (warn) {
                    OutlinedTextField(
                        reason, { reason = it.take(200) },
                        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
                        label = { Text("Content warning: what readers see before they reveal it") },
                        singleLine = true, enabled = !busy, keyboardOptions = Prose,
                    )
                }
                HorizontalDivider()
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    val room = !busy && media.size + uploading < 4
                    IconButton(Icons.photo, "Photo or video", enabled = room) {
                        pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                    }
                    IconButton(Glyph.gif, "GIF", enabled = room) { sheet = "gif" }
                    if (mine.isNotEmpty()) IconButton(Icons.smile, "Emoji", enabled = !busy) { sheet = "emoji" }
                    IconButton(Icons.warning, "Content warning", tint = if (warn) Skin.danger else Skin.muted, enabled = !busy) { warn = !warn }
                    Box {
                        val bits = if (pow < 0) usualPow else pow
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            IconButton(Icons.pickaxe, "Proof of work", tint = if (bits > 0) Skin.accent else Skin.muted, enabled = !busy) { choosingPow = true }
                            if (bits > 0) Text("$bits", color = Skin.accent, style = MaterialTheme.typography.labelMedium)
                        }
                        DropdownMenu(choosingPow, { choosingPow = false }) {
                            // More bits take longer to work out, and more battery.
                            for ((label, value) in listOf((if (usualPow > 0) "Your usual ($usualPow bits)" else "Your usual (none)") to -1, "None" to 0, "16 bits" to 16, "20 bits" to 20, "24 bits" to 24)) {
                                DropdownMenuItem(text = { Text(label, color = if (pow == value) Skin.text else Skin.muted) }, onClick = { pow = value; choosingPow = false })
                            }
                        }
                    }
                }
            }
            1 -> Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(question, { question = it }, Modifier.fillMaxWidth().heightIn(min = 90.dp), label = { Text("Your question") }, enabled = !busy, keyboardOptions = Prose)
                options.forEachIndexed { i, option ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        OutlinedTextField(option, { options[i] = it.take(200) }, Modifier.weight(1f), label = { Text("Option ${i + 1}") }, singleLine = true, enabled = !busy, keyboardOptions = Prose)
                        if (options.size > 2) TextButton(onClick = { options.removeAt(i) }, enabled = !busy) { Text("✕", color = Skin.muted) }
                    }
                }
                if (options.size < 12) TextButton(onClick = { options.add("") }, enabled = !busy) { Text("+ Add option") }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Switch(multiple, { multiple = it }, enabled = !busy)
                    Text("People can pick more than one")
                }
                Text("Closes in", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for ((label, hours) in listOf<Pair<String, ULong?>>("Never" to null, "1 hour" to 1uL, "1 day" to 24uL, "3 days" to 72uL, "1 week" to 168uL)) {
                        val on = closes == hours
                        Text(
                            label,
                            Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(enabled = !busy) { closes = hours }.padding(horizontal = 10.dp, vertical = 6.dp),
                            color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
                        )
                    }
                }
            }
            3 -> VoiceTab(Modifier.fillMaxWidth().weight(1f), !busy, voice) { voice = it }
            else -> Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(title, { title = it }, Modifier.fillMaxWidth(), label = { Text("What's happening") }, singleLine = true, enabled = !busy, keyboardOptions = Prose)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Switch(allDay, { allDay = it }, enabled = !busy)
                    Text("All day")
                }
                When("Starts", starts, allDay, !busy) { starts = it }
                When("Ends (optional)", ends, allDay, !busy) { ends = it }
                OutlinedTextField(where, { where = it }, Modifier.fillMaxWidth(), label = { Text("Where") }, singleLine = true, enabled = !busy, keyboardOptions = Prose)
                OutlinedTextField(about, { about = it }, Modifier.fillMaxWidth().heightIn(min = 120.dp), label = { Text("Details") }, enabled = !busy, keyboardOptions = Prose)
            }
        }
    }

    if (sheet == "gif") {
        GifSheet({ sheet = "" }) { url ->
            sheet = ""
            val gif = session.core.gifAttachment(url)
            if (gif != null && media.none { it.url == gif.url } && media.size + uploading < 4) media.add(gif)
        }
    }
    if (sheet == "drafts") {
        DraftsSheet(draftId, { sheet = "" }) { d ->
            sheet = ""
            // It opens as what it is: a note, a reply or a quote.
            session.back()
            session.open(Screen.Write(d.replyTo, d.quoting, d))
        }
    }
    if (sheet == "emoji") {
        EmojiSheet(mine, { sheet = "" }) { e ->
            sheet = ""
            // ":code:" goes in where the cursor is; it posts as the image.
            val at = text.selection.end
            val word = ":${e.code}: "
            text = TextFieldValue(text.text.take(at) + word + text.text.drop(at), TextRange(at + word.length))
            emoji[e.code] = e
        }
    }
}

/** A date (and time, unless it's all day), picked with the system's pickers. */
@Composable
private fun When(label: String, at: Long?, allDay: Boolean, enabled: Boolean, set: (Long?) -> Unit) {
    val context = LocalContext.current
    val shown = when {
        at == null -> "Pick…"
        allDay -> DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(at))
        else -> DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(at))
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), color = Skin.muted)
        TextButton(enabled = enabled, onClick = {
            val c = Calendar.getInstance().apply { if (at != null) timeInMillis = at else { add(Calendar.HOUR_OF_DAY, 1); set(Calendar.MINUTE, 0) } }
            DatePickerDialog(context, { _, y, m, d ->
                c.set(y, m, d)
                c.set(Calendar.SECOND, 0)
                c.set(Calendar.MILLISECOND, 0)
                if (allDay) set(c.timeInMillis)
                else TimePickerDialog(context, { _, h, min ->
                    c.set(Calendar.HOUR_OF_DAY, h)
                    c.set(Calendar.MINUTE, min)
                    set(c.timeInMillis)
                }, c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE), android.text.format.DateFormat.is24HourFormat(context)).show()
            }, c.get(Calendar.YEAR), c.get(Calendar.MONTH), c.get(Calendar.DAY_OF_MONTH)).show()
        }) { Text(shown) }
        if (at != null) TextButton(enabled = enabled, onClick = { set(null) }) { Text("✕", color = Skin.muted) }
    }
}
