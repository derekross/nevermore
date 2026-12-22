package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import org.json.JSONObject
import uniffi.nm_mobile.NoteRow

/**
 * A profile's Media tab: their picture posts (NIP-68) as a grid of squares,
 * newest first, under the profile's top. Tap one to open the post. Pictures
 * load by themselves only from people whose media does (Settings › Media);
 * otherwise one tap shows them all.
 */
@Composable
fun PictureGrid(live: LiveColumn, header: @Composable () -> Unit) {
    val session = LocalSession.current
    val snapshot by live.snapshot.collectAsState()
    val rows = snapshot?.rows ?: emptyList()
    val grid = live.grid
    var revealed by remember { mutableStateOf(false) }

    // Near the end: bring the page before.
    val nearEnd by remember {
        derivedStateOf {
            val last = grid.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
            grid.layoutInfo.totalItemsCount > 0 && last >= grid.layoutInfo.totalItemsCount - 12
        }
    }
    LaunchedEffect(nearEnd, rows.size) { if (nearEnd && rows.isNotEmpty()) live.loadOlder() }

    LazyVerticalGrid(
        GridCells.Fixed(3), Modifier.fillMaxSize(), state = grid,
        horizontalArrangement = Arrangement.spacedBy(2.dp), verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        item(key = "header", span = { GridItemSpan(maxLineSpan) }) { Column { header() } }
        val allowed = revealed || Skin.strangerMedia
        if (!allowed && rows.any { !it.autoload }) item(key = "ask", span = { GridItemSpan(maxLineSpan) }) {
            Column(Modifier.fillMaxWidth().background(Skin.raised).clickable { revealed = true }.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("You don't follow this person. Loading their pictures shows the servers they're on your address.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                Text("Show pictures", color = Skin.link, style = MaterialTheme.typography.labelLarge)
            }
        }
        items(rows, key = { it.key }) { row -> Tile(row, allowed || row.autoload) { if (row.id.isNotEmpty()) session.open(Screen.Thread(row.id)) } }
        if (rows.isEmpty()) item(key = "status", span = { GridItemSpan(maxLineSpan) }) {
            Text(
                if (snapshot == null || snapshot?.loading == true) "Looking for pictures…" else "No picture posts yet.",
                Modifier.fillMaxWidth().padding(24.dp), color = Skin.muted, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center,
            )
        }
        item(key = "end", span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.navigationBarsPadding().padding(bottom = 24.dp)) }
    }
}

@Composable
private fun Tile(row: NoteRow, loads: Boolean, open: () -> Unit) {
    val card = remember(row.card) { runCatching { JSONObject(row.card) }.getOrNull() }
    val title = card?.optString("title").orEmpty()
    // Why it's covered: a filter of yours, or the author's own warning.
    val covered = row.hidden.ifEmpty { card?.optString("warning").orEmpty() }
    var failed by remember(row.key) { mutableStateOf(false) }
    val shown = loads && covered.isEmpty() && row.images.isNotEmpty() && !failed
    val said = buildString {
        append("Picture post")
        if (title.isNotEmpty()) append(": $title")
        if (row.images.size > 1) append(", ${row.images.size} pictures")
        if (covered.isNotEmpty()) append(", $covered")
    }
    Box(
        Modifier.fillMaxWidth().aspectRatio(1f).background(Skin.raised).semantics(mergeDescendants = true) { contentDescription = said }.clickable(onClickLabel = "open the post", onClick = open),
        contentAlignment = Alignment.Center,
    ) {
        if (shown) AsyncImage(row.images[0], null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, onError = { failed = true })
        else Text(
            when {
                covered.isNotEmpty() -> covered
                failed -> "Couldn't load"
                else -> title.ifEmpty { card?.optString("summary").orEmpty() }.ifEmpty { "Picture" }
            },
            Modifier.padding(8.dp), color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 4, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
        )
        // Several pictures in the post.
        if (row.images.size > 1) Text(
            "1/${row.images.size}",
            Modifier.align(Alignment.TopEnd).padding(6.dp).background(Color.Black.copy(alpha = 0.6f)).padding(horizontal = 6.dp, vertical = 2.dp),
            color = Color.White, style = MaterialTheme.typography.labelSmall,
        )
    }
}
