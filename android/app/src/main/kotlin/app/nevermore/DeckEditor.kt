package app.nevermore

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.nm_mobile.DeckEdit

/** What can be added without typing anything: (kind, value, name, what it shows). */
private val READY = listOf(
    listOf("builtin", "notes", "Notes", "New posts from people you follow"),
    listOf("beyond", "", "Beyond my follows", "New posts from people TrustR trusts"),
    listOf("builtin", "conversations", "Conversations", "Replies from people you follow"),
    listOf("builtin", "notifications", "Notifications", "Replies, zaps and follows"),
    listOf("builtin", "articles", "Articles", "Long-form from people you follow"),
    listOf("builtin", "bookmarks", "Bookmarks", "Notes you saved"),
    listOf("widget", "people", "People to follow", "Followed by people you follow"),
    listOf("widget", "live", "Live now", "Streams and rooms in your network"),
    listOf("widget", "stats", "Your week", "What your posts got this week"),
    listOf("widget", "trending", "Trending", "What your network is talking about"),
    listOf("widget", "readlater", "Read later", "Articles you bookmarked"),
    listOf("widget", "searches", "Saved searches", "Your search columns, counted"),
)

/** What needs a word from you: (kind, name, what to type). */
private val TYPED = listOf(
    Triple("hashtag", "Hashtag", "#hashtag"),
    Triple("search", "Search", "Words to search for"),
    Triple("person", "A person", "Their npub"),
    Triple("link", "A shared column", "Its link (naddr… or nevent…)"),
)

/**
 * Your decks and their columns: add, rename, reorder, remove. They're your
 * account's, so a change here shows on the desktop too.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DeckEditor() {
    val session = LocalSession.current
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    // What's being named: "deck:new", "deck:<id>" or "column:<id>".
    var naming by remember { mutableStateOf("") }
    // The deck whose icon is being chosen.
    var iconFor by remember { mutableStateOf("") }
    var deleting by remember { mutableStateOf(false) }
    // The column being asked about before it is removed.
    var removing by remember { mutableStateOf("") }
    // The column whose menu is open, and the form: "new" or a column's id.
    var menuFor by remember { mutableStateOf("") }
    var forming by remember { mutableStateOf("") }
    var form by remember { mutableStateOf<uniffi.nm_mobile.ColumnForm?>(null) }
    var updating by remember { mutableStateOf("") }
    val context = LocalContext.current
    // Newer versions of columns you imported.
    LaunchedEffect(Unit) { runCatching { session.core.syncColumns() }.onSuccess { session.decks = it } }
    val decks = session.decks?.decks ?: emptyList()
    val deck = decks.getOrNull(session.active)

    val change: (suspend () -> uniffi.nm_mobile.Decks) -> Unit = { work ->
        busy = true
        error = ""
        session.scope.launch {
            try {
                val now = work()
                forming = ""
                session.decks = now
                session.active = session.active.coerceIn(0, (now.decks.size - 1).coerceAtLeast(0))
            } catch (e: Exception) {
                error = e.said("That change didn't go through")
            }
            busy = false
        }
    }
    val edit: (DeckEdit) -> Unit = { e -> change { session.core.editDecks(e) } }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text("Decks and columns", style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (error.isNotEmpty()) Text(error, color = Skin.danger)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                decks.forEachIndexed { i, d ->
                    val on = i == session.active
                    Row(
                        Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable { session.active = i }.padding(horizontal = 14.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (d.hasIcon) DeckMark(d.face, if (on) Skin.text else Skin.muted, 18.dp, Modifier.padding(end = 8.dp))
                        Text(d.name, color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge)
                    }
                }
                Text(
                    "+ New deck",
                    Modifier.border(1.dp, Skin.line).clickable(enabled = !busy) { naming = "deck:new" }.padding(horizontal = 14.dp, vertical = 9.dp),
                    color = Skin.link, style = MaterialTheme.typography.labelLarge,
                )
            }
            if (deck != null) {
                Row {
                    TextButton(enabled = !busy, onClick = { naming = "deck:${deck.id}" }) { Text("Rename deck") }
                    TextButton(enabled = !busy, onClick = { iconFor = deck.id }) { Text("Change icon") }
                    if (decks.size > 1) TextButton(enabled = !busy, onClick = { deleting = true }) { Text("Delete deck", color = Skin.danger) }
                }
                HorizontalDivider()
                if (deck.columns.isEmpty()) Text("This deck has no columns yet.", color = Skin.muted)
                deck.columns.forEachIndexed { i, column ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).clickable(enabled = !busy) { menuFor = column.id }) {
                            Text(column.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            val notes = listOfNotNull(
                                column.subtitle.takeIf { it.isNotEmpty() }, "shared".takeIf { column.shared },
                                "update waiting".takeIf { column.waiting.isNotEmpty() },
                            )
                            if (notes.isNotEmpty()) Text(notes.joinToString(" · "), color = if (column.waiting.isNotEmpty()) Skin.link else Skin.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            DropdownMenu(menuFor == column.id, { menuFor = "" }) {
                                DropdownMenuItem({ Text("Rename") }, { menuFor = ""; naming = "column:${column.id}" })
                                if (column.editable) DropdownMenuItem({ Text("Change filters") }, {
                                    menuFor = ""
                                    session.scope.launch { form = session.core.columnForm(column.id); error = ""; if (form != null) forming = column.id }
                                })
                                if (column.editable) DropdownMenuItem({ Text(if (column.shared) "Update and copy share link" else "Share this column") }, {
                                    menuFor = ""
                                    session.scope.launch {
                                        runCatching { session.core.shareColumn(column.id) }
                                            .onSuccess { context.copy("nostr:$it", "Shared. Link copied"); session.decks = session.core.decks() }
                                            .onFailure { error = it.said("That didn't share") }
                                    }
                                })
                                if (column.shared) DropdownMenuItem({ Text("Stop sharing") }, { menuFor = ""; change { session.core.unshareColumn(column.id) } })
                                if (column.waiting.isNotEmpty()) DropdownMenuItem({ Text("See the update") }, { menuFor = ""; updating = column.id })
                            }
                        }
                        TextButton(enabled = !busy && i > 0, onClick = { edit(DeckEdit.MoveColumn(column.id, -1)) }, modifier = Modifier.semantics { contentDescription = "Move ${column.title} up" }) { Icon(Glyph.up, Skin.link, 18.dp) }
                        TextButton(enabled = !busy && i < deck.columns.size - 1, onClick = { edit(DeckEdit.MoveColumn(column.id, 1)) }, modifier = Modifier.semantics { contentDescription = "Move ${column.title} down" }) { Icon(Glyph.down, Skin.link, 18.dp) }
                        TextButton(enabled = !busy, onClick = { removing = column.id }, modifier = Modifier.semantics { contentDescription = "Remove ${column.title}" }) { Text("✕", color = Skin.danger) }
                    }
                }
                TextButton(enabled = !busy, onClick = { adding = true }) { Text("+ Add a column") }
                Text("Tap a column for more: rename, change its filters, share it. Columns built with Lenore on the desktop show here too; new ones on the phone are built by hand.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
            }
        }
    }

    if (adding && deck != null) {
        var typing by remember { mutableStateOf<Triple<String, String, String>?>(null) }
        var value by remember { mutableStateOf("") }
        val picked = typing
        AlertDialog(
            onDismissRequest = { adding = false },
            title = { Text(if (picked == null) "Add a column" else picked.second) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    if (picked != null) {
                        OutlinedTextField(value, { value = it }, Modifier.fillMaxWidth(), label = { Text(picked.third) }, singleLine = true)
                    } else {
                        for ((kind, name, _) in TYPED) {
                            Text("$name…", Modifier.fillMaxWidth().clickable { typing = TYPED.first { it.first == kind } }.padding(vertical = 9.dp), color = Skin.link)
                        }
                        Text("Build one by hand…", Modifier.fillMaxWidth().clickable { adding = false; form = null; error = ""; forming = "new" }.padding(vertical = 9.dp), color = Skin.link)
                        HorizontalDivider()
                        for ((kind, key, name, about) in READY) {
                            val there = deck.columns.any { it.feed == (if (kind == "widget") "widget:$key" else key) }
                            Column(Modifier.fillMaxWidth().clickable(enabled = !there) { adding = false; edit(DeckEdit.AddColumn(deck.id, kind, key)) }.padding(vertical = 7.dp)) {
                                Text(if (there) "$name (already here)" else name, color = if (there) Skin.muted else Skin.text)
                                Text(about, color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    }
                }
            },
            confirmButton = {
                if (picked != null) TextButton(enabled = value.isNotBlank(), onClick = {
                    adding = false
                    if (picked.first == "link") change { session.core.importColumn(deck.id, value.trim()) }
                    else edit(DeckEdit.AddColumn(deck.id, picked.first, value.trim()))
                }) { Text("Add") }
            },
            dismissButton = { TextButton(onClick = { adding = false }) { Text("Cancel") } },
        )
    }
    if (forming.isNotEmpty() && deck != null) {
        ColumnFormDialog(if (forming == "new") null else form, error, { forming = "" }) { filled ->
            edit(if (forming == "new") DeckEdit.AddCustom(deck.id, filled) else DeckEdit.EditCustom(forming, filled))
        }
    }
    val waiting = deck?.columns?.firstOrNull { it.id == updating }
    if (waiting != null) {
        AlertDialog(
            onDismissRequest = { updating = "" },
            title = { Text("A newer ${waiting.title}") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Its author changed this column. The new version reads from relays yours doesn't. A relay you connect to sees your address and what you ask it for:")
                    for (r in waiting.waiting) Text(r, color = Skin.link, style = MaterialTheme.typography.bodySmall)
                }
            },
            confirmButton = { TextButton(onClick = { updating = ""; change { session.core.acceptColumnUpdate(waiting.id) } }) { Text("Take the update") } },
            dismissButton = { TextButton(onClick = { updating = "" }) { Text("Not now") } },
        )
    }
    if (naming.isNotEmpty()) {
        val (what, id) = naming.split(":", limit = 2).let { it[0] to it[1] }
        var name by remember(naming) {
            mutableStateOf(
                when {
                    what == "column" -> deck?.columns?.firstOrNull { it.id == id }?.title ?: ""
                    id == "new" -> ""
                    else -> decks.firstOrNull { it.id == id }?.name ?: ""
                },
            )
        }
        AlertDialog(
            onDismissRequest = { naming = "" },
            title = { Text(if (what == "column") "Rename column" else if (id == "new") "New deck" else "Rename deck") },
            text = { OutlinedTextField(name, { name = it.take(60) }, label = { Text("Name") }, singleLine = true) },
            confirmButton = {
                TextButton(enabled = name.isNotBlank(), onClick = {
                    naming = ""
                    when {
                        what == "column" -> edit(DeckEdit.RenameColumn(id, name))
                        id == "new" -> change {
                            val now = session.core.editDecks(DeckEdit.AddDeck(name))
                            // Go to the deck just made.
                            session.active = now.decks.size - 1
                            now
                        }
                        else -> edit(DeckEdit.RenameDeck(id, name))
                    }
                }) { Text("Save") }
            },
            dismissButton = { TextButton(onClick = { naming = "" }) { Text("Cancel") } },
        )
    }
    deck?.columns?.find { it.id == removing }?.let { column ->
        AlertDialog(
            onDismissRequest = { removing = "" },
            title = { Text("Remove ${column.title}?") },
            text = { Text("The column goes from this deck on all your devices. Its notes aren't touched, but the column would have to be built again.") },
            confirmButton = { TextButton(onClick = { removing = ""; edit(DeckEdit.RemoveColumn(column.id)) }) { Text("Remove", color = Skin.danger) } },
            dismissButton = { TextButton(onClick = { removing = "" }) { Text("Keep") } },
        )
    }
    decks.find { it.id == iconFor }?.let { d ->
        DeckIconSheet(d, { iconFor = "" }) { icon -> iconFor = ""; edit(DeckEdit.SetDeckIcon(d.id, icon)) }
    }
    if (deleting && deck != null) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text("Delete ${deck.name}?") },
            text = { Text("The deck and its ${deck.columns.size} columns go from all your devices. Your notes and follows aren't touched.") },
            confirmButton = { TextButton(onClick = { deleting = false; edit(DeckEdit.DeleteDeck(deck.id)) }) { Text("Delete", color = Skin.danger) } },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Keep") } },
        )
    }
}
