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
        DraftList(current, Modifier.fillMaxWidth().heightIn(max = 460.dp), picked)
    }
}

/** Your note drafts as a list (without `current`, the one being written). */
@Composable
fun DraftList(current: String, modifier: Modifier, picked: (Draft) -> Unit) {
    val session = LocalSession.current
    var drafts by remember { mutableStateOf<List<Draft>?>(null) }
    LaunchedEffect(Unit) {
        drafts = runCatching { session.core.noteDrafts() }.getOrDefault(emptyList())
        // Then any from your other devices (your signer opens each new one).
        if (runCatching { session.core.fetchRelayNoteDrafts() }.getOrDefault(0u) > 0u) {
            drafts = runCatching { session.core.noteDrafts() }.getOrDefault(emptyList())
        }
    }
    run {
        LazyColumn(modifier) {
            val shown = drafts?.filter { it.d != current } ?: emptyList()
            if (drafts != null && shown.isEmpty()) item { Text("No drafts.", Modifier.padding(20.dp), color = Skin.muted) }
            rows(shown, key = { it.d }) { d ->
                Column(Modifier.fillMaxWidth().clickable { picked(d) }.padding(horizontal = 20.dp, vertical = 12.dp)) {
                    val about = when {
                        d.replyTo != null -> "Reply" + (d.replyTo?.author?.takeIf { it.isNotEmpty() }?.let { " to $it" } ?: "")
                        d.quoting != null -> "Quote" + (d.quoting?.author?.takeIf { it.isNotEmpty() }?.let { " of $it" } ?: "")
                        else -> "Note"
                    }
                    Text("$about · ${age(d.savedAt)}", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                    Text(d.typed.ifBlank { "(nothing written yet)" }, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
    }
}
