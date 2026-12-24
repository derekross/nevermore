package app.nevermore

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items as rows
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import uniffi.nm_mobile.ArticleText
import uniffi.nm_mobile.Draft
import uniffi.nm_mobile.Emoji
import uniffi.nm_mobile.Gif

/** Pick a GIF: what's trending, or search. It's linked in the post, not uploaded. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GifSheet(close: () -> Unit, picked: (String) -> Unit) {
    val session = LocalSession.current
    var typed by remember { mutableStateOf("") }
    var asked by remember { mutableStateOf("") }
    var gifs by remember { mutableStateOf<List<Gif>>(emptyList()) }
    var note by remember { mutableStateOf("Loading…") }
    LaunchedEffect(asked) {
        note = "Loading…"
        try {
            gifs = session.core.gifs(asked)
            note = if (gifs.isEmpty()) "No GIFs for that." else ""
        } catch (e: Exception) {
            gifs = emptyList()
            note = e.said("Couldn't reach the GIF service")
        }
    }
    ModalBottomSheet(onDismissRequest = close, containerColor = Skin.bg, contentColor = Skin.text) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                typed, { typed = it.take(80) }, Modifier.fillMaxWidth(),
                placeholder = { Text("Search GIFs") }, singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { asked = typed.trim() }),
            )
            if (note.isNotEmpty()) Text(note, color = Skin.muted, style = MaterialTheme.typography.labelMedium)
            LazyVerticalGrid(GridCells.Fixed(3), Modifier.fillMaxWidth().heightIn(max = 460.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(gifs, key = { it.url }) { gif ->
                    AsyncImage(gif.url, gif.title, Modifier.fillMaxWidth().aspectRatio(1f).clickable { picked(gif.url) }, contentScale = ContentScale.Crop)
                }
            }
        }
    }
}

/** Pick one of your custom emoji. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EmojiSheet(mine: List<Emoji>, close: () -> Unit, picked: (Emoji) -> Unit) {
    ModalBottomSheet(onDismissRequest = close, containerColor = Skin.bg, contentColor = Skin.text) {
        LazyVerticalGrid(GridCells.Adaptive(64.dp), Modifier.fillMaxWidth().heightIn(max = 460.dp).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(mine, key = { "${it.set}:${it.code}" }) { e ->
                Column(Modifier.clickable { picked(e) }, horizontalAlignment = Alignment.CenterHorizontally) {
                    AsyncImage(e.url, e.code, Modifier.size(40.dp))
                    Text(e.code, color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

/** Your other drafts, newest first: pick one to carry on with it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DraftsSheet(current: String, close: () -> Unit, picked: (Draft) -> Unit) {
    ModalBottomSheet(onDismissRequest = close, containerColor = Skin.bg, contentColor = Skin.text) {
        DraftList(current, Modifier.fillMaxWidth().heightIn(max = 460.dp), picked = picked)
    }
}

/**
 * Your note drafts as a list (without `current`, the one being written),
 * newest first. With `article`, your article drafts are among them.
 */
@Composable
fun DraftList(current: String, modifier: Modifier, article: ((ArticleText) -> Unit)? = null, picked: (Draft) -> Unit) {
    val session = LocalSession.current
    var notes by remember { mutableStateOf<List<Draft>?>(null) }
    var articles by remember { mutableStateOf<List<ArticleText>>(emptyList()) }
    suspend fun readNotes() { notes = runCatching { session.core.noteDrafts() }.getOrDefault(emptyList()) }
    suspend fun readArticles() { articles = runCatching { session.core.articleDrafts() }.getOrDefault(emptyList()) }
    // What's on this phone, then any from your other devices (your signer
    // opens each new one).
    LaunchedEffect(Unit) {
        if (article != null) readArticles()
        readNotes()
        if (runCatching { session.core.fetchRelayNoteDrafts() }.getOrDefault(0u) > 0u) readNotes()
        if (article != null && runCatching { session.core.fetchArticleDrafts() }.getOrDefault(0u) > 0u) readArticles()
    }
    // Either kind, by when it was saved.
    val shown = remember(notes, articles, current) {
        (notes.orEmpty().filter { it.d != current }.map { it.savedAt to (it as Any) } + articles.map { it.savedAt to (it as Any) })
            .sortedByDescending { it.first }.map { it.second }
    }
    LazyColumn(modifier) {
        if (notes != null && shown.isEmpty()) item { Text("No drafts.", Modifier.padding(20.dp), color = Skin.muted) }
        rows(shown, key = { if (it is Draft) "note:${it.d}" else "article:${(it as ArticleText).d}" }) { d ->
            when (d) {
                is Draft -> {
                    val about = when {
                        d.replyTo != null -> "Reply" + (d.replyTo?.author?.takeIf { it.isNotEmpty() }?.let { " to $it" } ?: "")
                        d.quoting != null -> "Quote" + (d.quoting?.author?.takeIf { it.isNotEmpty() }?.let { " of $it" } ?: "")
                        else -> "Note"
                    }
                    DraftRow("$about · ${age(d.savedAt)}", d.typed.ifBlank { "(nothing written yet)" }) { picked(d) }
                }
                is ArticleText -> DraftRow(
                    (if (d.publishedAt > 0uL) "Edits to a published article" else "Article") + " · ${age(d.savedAt)}",
                    d.title.ifBlank { d.body.trim().ifBlank { "Untitled" } },
                ) { article?.invoke(d) }
            }
        }
    }
}

@Composable
private fun DraftRow(about: String, text: String, open: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = open).padding(horizontal = 20.dp, vertical = 12.dp)) {
        Text(about, color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        Text(text, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
    }
}
