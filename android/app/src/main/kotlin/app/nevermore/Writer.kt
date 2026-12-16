package app.nevermore

import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.ArticleBlock
import uniffi.nm_mobile.ArticleText
import java.text.DateFormat
import java.util.Date

/**
 * Pick one picture and upload it to your media servers (its metadata is
 * stripped first). Returns what starts the picker, and whether an upload is
 * under way.
 */
@Composable
fun rememberPictureUpload(failed: (String) -> Unit, done: (String) -> Unit): Pair<() -> Unit, Boolean> {
    val session = LocalSession.current
    val context = LocalContext.current
    var busy by remember { mutableStateOf(false) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        busy = true
        session.scope.launch {
            try {
                val mime = context.contentResolver.getType(uri) ?: "image/jpeg"
                val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "jpg"
                val bytes = withContext(Dispatchers.IO) { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }
                if (bytes == null || bytes.size > 30_000_000) failed("That picture is too large (30 MB at most).")
                else done(session.core.upload(bytes, "upload.$ext").url)
            } catch (e: Exception) {
                failed(e.said("The upload didn't go through"))
            } finally {
                busy = false
            }
        }
    }
    return Pair({ pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }, busy)
}

/**
 * Write an article in markdown: a new one, a draft, or (`edit`) one of your
 * published articles. Leaving keeps what you wrote as a draft on this phone.
 */
@Composable
fun ArticleWriter(edit: String, seed: String = "") {
    val session = LocalSession.current
    val context = LocalContext.current
    var d by remember { mutableStateOf("") }
    var publishedAt by remember { mutableStateOf(0uL) }
    var title by remember { mutableStateOf("") }
    var summary by remember { mutableStateOf("") }
    var image by remember { mutableStateOf("") }
    var tags by remember { mutableStateOf("") }
    var body by remember { mutableStateOf(TextFieldValue(seed)) }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(edit.isNotEmpty()) }
    // What was last saved or loaded: leaving saves only if it changed.
    var kept by remember { mutableStateOf("") }
    var menu by remember { mutableStateOf(false) }
    var sheet by remember { mutableStateOf("") }
    var drafts by remember { mutableStateOf<List<ArticleText>>(emptyList()) }
    var round by remember { mutableIntStateOf(0) }

    fun now() = ArticleText(d, title, summary, image, tags.split(' ', ',').filter { it.isNotBlank() }, body.text, publishedAt, 0uL)
    fun mark() = listOf(title, summary, image, tags, body.text).joinToString("\u0000")
    fun load(a: ArticleText) {
        d = a.d; publishedAt = a.publishedAt; title = a.title; summary = a.summary; image = a.image
        tags = a.hashtags.joinToString(" "); body = TextFieldValue(a.body)
        kept = mark()
    }
    val started = title.isNotBlank() || body.text.isNotBlank()
    val leave: () -> Unit = {
        if (started && mark() != kept) {
            val draft = now()
            session.scope.launch {
                runCatching { session.core.saveArticleDraft(draft, false) }
                    .onSuccess { context.say("Kept as a draft") }
                    .onFailure { context.say(it.said("The draft didn't save")) }
            }
        }
        session.back()
    }
    BackHandler(onBack = leave)
    LaunchedEffect(edit) {
        if (edit.isNotEmpty()) {
            runCatching { session.core.articleToEdit(edit) }.onSuccess { load(it) }.onFailure { error = it.said("Couldn't open that article") }
            busy = false
        }
    }
    LaunchedEffect(round) { drafts = session.core.articleDrafts() }
    val (pickTop, sendingTop) = rememberPictureUpload({ error = it }) { image = it }
    val (pickInline, sendingInline) = rememberPictureUpload({ error = it }) { url ->
        // Into the text where the cursor is, on its own line.
        val at = body.selection.start.coerceIn(0, body.text.length)
        val piece = "\n\n![]($url)\n\n"
        body = TextFieldValue(body.text.substring(0, at) + piece + body.text.substring(at), TextRange(at + piece.length))
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = leave)
            Text(if (publishedAt > 0uL) "Edit article" else "Article", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Box {
                TextButton(onClick = { menu = true }) { Text("More") }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem({ Text("Preview") }, { menu = false; sheet = "preview" })
                    DropdownMenuItem({ Text("Drafts" + if (drafts.isNotEmpty()) " (${drafts.size})" else "") }, { menu = false; sheet = "drafts" })
                    DropdownMenuItem({ Text("Save draft to my relays") }, enabled = started && !busy, onClick = {
                        menu = false
                        busy = true
                        val draft = now()
                        session.scope.launch {
                            runCatching { session.core.saveArticleDraft(draft, true) }
                                .onSuccess { d = it.d; kept = mark(); round++; context.say("Saved, encrypted, to your relays") }
                                .onFailure { error = it.said("The draft didn't save") }
                            busy = false
                        }
                    })
                }
            }
            Button(enabled = !busy && title.isNotBlank() && body.text.isNotBlank(), onClick = {
                busy = true
                error = ""
                val draft = now()
                session.scope.launch {
                    runCatching { session.core.publishArticle(draft) }
                        .onSuccess { at -> session.back(); if (edit.isEmpty()) session.open(Screen.Article(at)) else context.say("Article updated") }
                        .onFailure { error = it.said("That didn't publish") }
                    busy = false
                }
            }) { Text(if (busy) "Working…" else if (publishedAt > 0uL) "Update" else "Publish") }
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (error.isNotEmpty()) Text(error, color = Skin.danger)
            OutlinedTextField(title, { title = it.take(200) }, Modifier.fillMaxWidth(), label = { Text("Title") }, singleLine = true)
            OutlinedTextField(summary, { summary = it.take(400) }, Modifier.fillMaxWidth(), label = { Text("Summary (optional)") }, maxLines = 3)
            OutlinedTextField(body, { body = it }, Modifier.fillMaxWidth().heightIn(min = 260.dp), label = { Text("Your article") }, supportingText = { Text("Markdown: # Heading, **bold**, *italic*, [link](https://…), - lists, > quotes.") })
            TextButton(enabled = !sendingInline, onClick = pickInline) { Text(if (sendingInline) "Uploading…" else "Add a picture to the text") }
            if (image.startsWith("https://")) AsyncImage(image, null, Modifier.fillMaxWidth().heightIn(max = 160.dp), contentScale = ContentScale.Crop)
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(enabled = !sendingTop, onClick = pickTop) { Text(if (sendingTop) "Uploading…" else if (image.isEmpty()) "Choose the picture at the top" else "Change the top picture") }
                if (image.isNotEmpty()) TextButton(onClick = { image = "" }) { Text("Remove", color = Skin.danger) }
            }
            OutlinedTextField(tags, { tags = it }, Modifier.fillMaxWidth(), label = { Text("Hashtags (optional)") }, singleLine = true)
            Text("Leaving keeps this as a draft on this phone.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }

    if (sheet == "preview") {
        val blocks = remember(body.text) { session.core.previewArticle(body.text) }
        AlertDialog(
            onDismissRequest = { sheet = "" },
            title = { Text(title.ifBlank { "Untitled article" }, style = MaterialTheme.typography.titleLarge) },
            text = { Column(Modifier.verticalScroll(rememberScrollState())) { ArticleBlocks(blocks, true) } },
            confirmButton = { TextButton(onClick = { sheet = "" }) { Text("Back to writing") } },
        )
    }
    if (sheet == "drafts") {
        var looking by remember { mutableStateOf(false) }
        AlertDialog(
            onDismissRequest = { sheet = "" },
            title = { Text("Drafts") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (drafts.isEmpty()) Text("No drafts on this phone.", color = Skin.muted)
                    for (draft in drafts) Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).clickable {
                            // What's open is kept first, so opening another loses nothing.
                            val open = now()
                            val changed = started && mark() != kept
                            session.scope.launch {
                                if (changed) runCatching { session.core.saveArticleDraft(open, false) }
                                load(draft)
                                round++
                            }
                            sheet = ""
                        }.padding(vertical = 6.dp)) {
                            Text(draft.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(draft.savedAt.toLong() * 1000)) + if (draft.publishedAt > 0uL) " · edits to a published article" else "",
                                color = Skin.muted, style = MaterialTheme.typography.labelSmall,
                            )
                        }
                        TextButton(onClick = {
                            session.scope.launch {
                                runCatching { session.core.deleteArticleDraft(draft.d) }
                                if (draft.d == d) d = ""
                                round++
                            }
                        }) { Text("✕", color = Skin.danger) }
                    }
                    TextButton(enabled = !looking, onClick = {
                        looking = true
                        session.scope.launch {
                            val found = runCatching { session.core.fetchArticleDrafts() }.getOrDefault(0u)
                            context.say(if (found == 0u) "No newer drafts on your relays" else "Found $found")
                            round++
                            looking = false
                        }
                    }) { Text(if (looking) "Looking…" else "Check my relays for drafts") }
                }
            },
            confirmButton = { TextButton(onClick = { sheet = "" }) { Text("Close") } },
        )
    }
}
