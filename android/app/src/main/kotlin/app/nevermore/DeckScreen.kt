package app.nevermore

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Decks

/**
 * A deck, one column at a time: swipe left and right between its columns,
 * or tap a name in the strip. The deck's name at the top switches decks.
 */
@Composable
fun DeckScreen() {
    val core = LocalSession.current.core
    var decks by remember { mutableStateOf<Decks?>(null) }
    var active by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        val loaded = core.decks()
        active = loaded.active.toInt().coerceIn(0, (loaded.decks.size - 1).coerceAtLeast(0))
        decks = loaded
    }
    val all = decks?.decks ?: return
    val deck = all.getOrNull(active) ?: return

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        var choosing by remember { mutableStateOf(false) }
        Box(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
            Row(
                Modifier.clickable(enabled = all.size > 1) { choosing = true },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(deck.name, style = MaterialTheme.typography.headlineSmall)
                if (all.size > 1) Text("  ▾", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            DropdownMenu(choosing, { choosing = false }) {
                all.forEachIndexed { i, d ->
                    DropdownMenuItem(text = { Text(d.name) }, onClick = { active = i; choosing = false })
                }
            }
        }
        // Each deck keeps its own place.
        if (deck.columns.isEmpty()) {
            Text("This deck has no columns yet.", Modifier.padding(16.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else key(deck.id) {
            // Columns stay open while their deck is shown, so swiping back to
            // one finds it where it was left.
            val open = remember { OpenColumns(core) }
            DisposableEffect(Unit) { onDispose { open.closeAll() } }
            val pager = rememberPagerState { deck.columns.size }
            val scope = rememberCoroutineScope()
            PrimaryScrollableTabRow(
                selectedTabIndex = pager.currentPage,
                edgePadding = 8.dp,
                containerColor = MaterialTheme.colorScheme.background,
                divider = {},
            ) {
                deck.columns.forEachIndexed { i, column ->
                    Tab(
                        selected = pager.currentPage == i,
                        onClick = { scope.launch { pager.animateScrollToPage(i) } },
                        selectedContentColor = MaterialTheme.colorScheme.onSurface,
                        unselectedContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                        text = { Text(column.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    )
                }
            }
            HorizontalDivider()
            HorizontalPager(pager, Modifier.fillMaxWidth().weight(1f), key = { deck.columns[it].id }) { page ->
                val column = deck.columns[page]
                // Dashboard columns show a summary of something, not a feed.
                if (column.feed.startsWith("widget:")) WidgetPage(column.feed.removePrefix("widget:")) else ColumnPage(open, column)
            }
        }
    }
}
