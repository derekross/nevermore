package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.runtime.collectAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.Surface
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * A deck, one column at a time: swipe left and right between its columns,
 * or tap a name in the strip. The menu switches decks.
 */
@Composable
fun DeckScreen() {
    val session = LocalSession.current
    val core = session.core
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) {
        if (session.decks == null) {
            val loaded = core.decks()
            session.active = loaded.active.toInt().coerceIn(0, (loaded.decks.size - 1).coerceAtLeast(0))
            session.decks = loaded
        }
    }
    // Decks from your other devices arrive a little after signing in (and
    // whenever they change there): show them without a restart.
    LaunchedEffect(Unit) {
        var seen = 0uL
        while (true) {
            seen = core.decksSynced(seen)
            val synced = runCatching { core.decks() }.getOrNull() ?: continue
            if (synced != session.decks) {
                session.active = synced.active.toInt().coerceIn(0, (synced.decks.size - 1).coerceAtLeast(0))
                session.decks = synced
            }
        }
    }
    // An old TrustR ranking: said once a session, when things have settled.
    val context = LocalContext.current
    LaunchedEffect(Unit) {
        if (session.trustrReminded) return@LaunchedEffect
        delay(15_000)
        val t = core.trustr()
        if (t.stale && !t.working) {
            session.trustrReminded = true
            context.say("Your TrustR ranking is getting old. Refresh it in Settings › Web of trust.")
        }
    }
    val all = session.decks?.decks ?: return
    val deck = all.getOrNull(session.active) ?: return

    // (Clipped: the bar slides away under the status bar, not over it.)
    Box(Modifier.fillMaxSize().statusBarsPadding().clipToBounds()) {
        // Each deck keeps its own place.
        if (deck.columns.isEmpty()) Column {
            DeckName(deck)
            Text("This deck has no columns yet.", Modifier.padding(16.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else key(deck.id) {
            // Columns stay open while their deck is shown, so swiping back to
            // one finds it where it was left.
            val open = remember { OpenColumns(core) }
            DisposableEffect(Unit) { onDispose { open.closeAll() } }
            val pager = rememberPagerState { deck.columns.size }
            // Swiping right on the first column, where there's nothing
            // further left, pulls the menu out.
            val far = with(LocalDensity.current) { 24.dp.toPx() }
            val pull = remember {
                object : NestedScrollConnection {
                    var pulled = 0f

                    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                        if (source == NestedScrollSource.UserInput && pager.currentPage == 0 && consumed.x == 0f && available.x > 0f) {
                            pulled += available.x
                            if (pulled > far) {
                                pulled = 0f
                                scope.launch { session.drawer.open() }
                            }
                        } else if (consumed.x != 0f) {
                            pulled = 0f
                        }
                        return Offset.Zero
                    }

                    override suspend fun onPreFling(available: Velocity): Velocity {
                        pulled = 0f
                        return Velocity.Zero
                    }
                }
            }
            val bar = remember { HidingBar(scope) }
            val room = with(LocalDensity.current) { bar.height.toDp() }
            LaunchedEffect(pager.currentPage) { bar.show() }
            HorizontalPager(pager, Modifier.fillMaxSize().nestedScroll(pull).nestedScroll(bar), key = { deck.columns[it].id }) { page ->
                val column = deck.columns[page]
                // Dashboard columns show a summary of something, not a feed.
                if (column.feed.startsWith("widget:")) WidgetPage(column.feed.removePrefix("widget:"), room) else ColumnPage(open, column, room, inView = pager.settledPage == page && session.stack.isEmpty())
            }
            // A surface, so taps on it don't reach the notes underneath.
            Surface(
                Modifier.fillMaxWidth().onSizeChanged { bar.height = it.height }.graphicsLayer { translationY = bar.offset },
                color = MaterialTheme.colorScheme.background,
            ) {
                Column {
                    DeckName(deck)
                    PrimaryScrollableTabRow(
                        selectedTabIndex = pager.currentPage,
                        edgePadding = 8.dp,
                        containerColor = MaterialTheme.colorScheme.background,
                        divider = {},
                    ) {
                        deck.columns.forEachIndexed { i, column ->
                            Tab(
                                selected = pager.currentPage == i,
                                onClick = {
                                    // A tap on the column you're already on: back to its top.
                                    // (It used to take two quick taps, which nothing on
                                    // screen suggested and a screen reader couldn't do.)
                                    val twice = pager.currentPage == i
                                    // Asking for the top is asking for what's new: a relay that dropped out is tried again.
                                    if (twice) Engine.nudge()
                                    scope.launch {
                                        if (twice && !column.feed.startsWith("widget:")) open.of(column).list.animateScrollToItem(0)
                                        else pager.animateScrollToPage(i)
                                    }
                                },
                                selectedContentColor = MaterialTheme.colorScheme.onSurface,
                                unselectedContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                                text = { Text(column.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            )
                        }
                    }
                    HorizontalDivider()
                    // With notes already on screen, a dead connection looks like a quiet feed: say so.
                    val offline by Engine.offline.collectAsState()
                    if (offline) {
                        Text(
                            "No connection. These are the notes saved on this phone; new ones arrive when you're back online.",
                            Modifier.fillMaxWidth().background(Skin.raised).padding(horizontal = 16.dp, vertical = 8.dp),
                            color = Skin.muted, style = MaterialTheme.typography.labelMedium,
                        )
                    }
                    // A note posted a moment ago, still being signed or sent.
                    if (session.sending > 0) {
                        Text(
                            if (session.sending == 1) "Sending your note…" else "Sending ${session.sending} notes…",
                            Modifier.fillMaxWidth().background(Skin.raised).padding(horizontal = 16.dp, vertical = 8.dp),
                            color = Skin.muted, style = MaterialTheme.typography.labelMedium,
                        )
                    }
                }
            }
        }
    }
}

/** The menu button, and the deck's icon and name: both open the menu. */
@Composable
private fun DeckName(deck: uniffi.nm_mobile.Deck) {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    Row(
        Modifier.fillMaxWidth().clickable { scope.launch { session.drawer.open() } }.padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Glyph.menu, size = 24.dp, modifier = Modifier.padding(end = 14.dp).semantics { contentDescription = "Menu" })
        if (deck.hasIcon) DeckMark(deck.face, Skin.text, 24.dp, Modifier.padding(end = 10.dp))
        Text(deck.name, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
