package app.nevermore

import uniffi.nm_mobile.NoteRow
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.Alignment
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Column
import uniffi.nm_mobile.ColumnListener
import uniffi.nm_mobile.Mobile
import uniffi.nm_mobile.OpenColumn
import uniffi.nm_mobile.Snapshot

/** One open column: the core's rows, read whenever they change. */
class LiveColumn(private val scope: CoroutineScope, core: Mobile, feed: String) {
    private val _snapshot = MutableStateFlow<Snapshot?>(null)
    val snapshot: StateFlow<Snapshot?> = _snapshot
    private val changed = Channel<Unit>(Channel.CONFLATED)
    private var column: OpenColumn? = null

    /** Where the reader is, kept while the column is open. */
    val list = LazyListState()
    /** The same, for a column shown as a grid of pictures. */
    val grid = androidx.compose.foundation.lazy.grid.LazyGridState()

    init {
        scope.launch {
            try {
                val opened = core.openColumn(feed, object : ColumnListener {
                    override fun changed() {
                        changed.trySend(Unit)
                    }
                }, java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L)
                column = opened
                _snapshot.value = opened.snapshot()
                // The core reports changes in bursts (a page of notes, then
                // their names, then their quotes): read once per burst.
                for (tick in changed) {
                    delay(60)
                    _snapshot.value = kept(_snapshot.value, opened.snapshot())
                }
            } catch (e: Exception) {
                _snapshot.value = Snapshot(false, e.said("Couldn't open this column"), emptyList(), true, null)
            }
        }
    }

    /**
     * The column as it now is, made of the rows it already had wherever
     * they're unchanged. Each change in the core sends every row again; a
     * card is only drawn again when its row is a different object, so
     * without this one new like redrew every note on screen.
     */
    private fun kept(old: Snapshot?, new: Snapshot): Snapshot {
        old ?: return new
        val before = HashMap<String, NoteRow>(old.rows.size * 2)
        for (row in old.rows) before[row.key] = row
        var changed = old.rows.size != new.rows.size
        val rows = new.rows.mapIndexed { i, row ->
            val was = before[row.key]
            if (was != null && was == row) {
                if (!changed && old.rows[i] !== was) changed = true
                was
            } else {
                changed = true
                row
            }
        }
        // Nothing at all changed: nothing is told.
        if (!changed && old.loading == new.loading && old.status == new.status && old.olderDone == new.olderDone && old.notices == new.notices) return old
        return Snapshot(new.loading, new.status, rows, new.olderDone, new.notices)
    }

    // Off the main thread: it waits for the column's lock, which the core
    // holds while it takes in a page of notes.
    fun loadOlder() { scope.launch { column?.loadOlder() } }
    fun wantCounts(id: String, fresh: Boolean = false) = column?.wantCounts(id, fresh)
    /** Notifications: show one sort. */
    fun filter(key: String) { scope.launch { column?.filterNotices(key) } }
    /** Notifications: everyone on a card. */
    suspend fun people(key: String) = kotlinx.coroutines.withContext(Dispatchers.Default) { column?.noticePeople(key) ?: emptyList() }
    /** Notifications: you've looked. */
    fun looked() { scope.launch { runCatching { column?.looked() } } }
    fun close() {
        column?.stop()
        changed.close()
    }
}

/** The columns of the deck on screen, opened as they are first shown. */
class OpenColumns(private val core: Mobile) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val live = HashMap<String, LiveColumn>()

    fun of(column: Column): LiveColumn = of(column.id, column.feed)

    fun of(id: String, feed: String): LiveColumn = live.getOrPut(id) { LiveColumn(scope, core, feed) }

    fun closeAll() {
        live.values.forEach { it.close() }
        live.clear()
        scope.cancel()
    }
}

@Composable
fun ColumnPage(open: OpenColumns, column: Column, top: Dp = 0.dp, inView: Boolean = true) = ColumnPage(open.of(column), top = top, inView = inView)

/** A column's rows. `header` scrolls away with them (a profile's top); `top` is room left for a bar over them; `inView`: it's the one on screen. */
@Composable
fun ColumnPage(live: LiveColumn, header: (@Composable () -> Unit)? = null, showContext: Boolean = true, top: Dp = 0.dp, inView: Boolean = true) {
    val snapshot by live.snapshot.collectAsState()
    val rows = snapshot?.rows ?: emptyList()
    val list = live.list

    // Near the end: bring the page before.
    val nearEnd by remember {
        derivedStateOf {
            val last = list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
            list.layoutInfo.totalItemsCount > 0 && last >= list.layoutInfo.totalItemsCount - 8
        }
    }
    LaunchedEffect(nearEnd, rows.size) { if (nearEnd && rows.isNotEmpty()) live.loadOlder() }

    val notices = snapshot?.notices
    val context = androidx.compose.ui.platform.LocalContext.current
    if (notices != null) {
        // A sort with little in it doesn't fill the screen: look back a few pages.
        LaunchedEffect(notices.filter) {
            repeat(10) {
                delay(800)
                if (live.snapshot.value?.olderDone != false || !nearEnd) return@LaunchedEffect
                live.loadOlder()
            }
        }
        // Seen once it's been on screen for a moment, and again as you scroll.
        if (inView) WhileShown(live) {
            delay(1500)
            live.looked()
            NotifyWorker.clearNews(context)
            androidx.compose.runtime.snapshotFlow { list.isScrollInProgress }.collect { if (!it) live.looked() }
        }
    }

    // At the very top, new notes should show. Left alone, the list holds on
    // to the note that was first and the new ones land out of sight above it.
    var first by remember { mutableStateOf<String?>(null) }
    val newest = rows.firstOrNull()?.key
    LaunchedEffect(newest) {
        val was = first
        first = newest
        if (was != null && newest != null && was != newest && header == null) {
            val top = list.layoutInfo.visibleItemsInfo.firstOrNull()
            // Scrolled down to read, you stay where you are.
            if (top != null && top.key == was && top.offset >= 0) list.scrollToItem(0)
        }
    }

    // Pull down at the top: ask the relays for what's new (one that dropped
    // out is tried again). Notes arrive by themselves; this is for when you
    // want to be sure.
    var refreshing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val pulled = androidx.compose.material3.pulltorefresh.rememberPullToRefreshState()
    androidx.compose.material3.pulltorefresh.PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = {
            refreshing = true
            Engine.nudge()
            scope.launch { delay(1200); refreshing = false }
        },
        state = pulled,
        indicator = {
            androidx.compose.material3.pulltorefresh.PullToRefreshDefaults.Indicator(
                state = pulled, isRefreshing = refreshing, modifier = Modifier.align(Alignment.TopCenter).padding(top = top),
            )
        },
        modifier = Modifier.fillMaxSize(),
    ) {
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(top = top)) {
        if (header != null) item(key = "header") { header() }
        if (notices != null) item(key = "sorts") { NoticeBarRow(notices) { live.filter(it) } }
        items(rows, key = { it.key }) { row ->
            if (row.key == notices?.earlier) EarlierLine()
            row.group?.let { card ->
                NoticeCardView(row, card) { live.people(row.key) }
                HorizontalDivider()
                return@items
            }
            LaunchedEffect(row.id) { if (row.id.isNotEmpty()) live.wantCounts(row.id) }
            NoteCard(row, showContext, refresh = { live.wantCounts(row.id, fresh = true) })
            HorizontalDivider()
        }
        val status = snapshot?.status ?: "Loading"
        if (rows.isEmpty() && status.isNotEmpty()) {
            item(key = "status") {
                Text(
                    status,
                    Modifier.fillMaxWidth().padding(24.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                )
                val session = LocalSession.current
                if (status.startsWith("TrustR is off")) Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    OutlinedButton(onClick = { session.open(Screen.Settings("trust")) }) { Text("Turn on TrustR") }
                }
            }
        }
        item(key = "end") { Box(Modifier.navigationBarsPadding().padding(bottom = 80.dp)) }
    }
    }
}
