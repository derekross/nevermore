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
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.text.DateFormat
import java.text.NumberFormat
import java.util.Date
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.nm_mobile.ColumnForm

/** The kinds of post a column can show: name, and the event kinds behind it. */
private val KINDS = listOf(
    "Notes" to listOf(1), "Reposts" to listOf(6, 16), "Articles" to listOf(30023), "Pictures" to listOf(20),
    "Videos" to listOf(21, 22), "Voice notes" to listOf(1222), "Highlights" to listOf(9802), "Polls" to listOf(1068),
    "Events" to listOf(31922, 31923), "Streams" to listOf(30311),
)

@Composable
private fun Pick(label: String, on: Boolean, tap: () -> Unit) = Text(
    label,
    Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(onClick = tap).padding(horizontal = 12.dp, vertical = 8.dp),
    color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
)

@Composable
private fun Label(text: String) = Text(text, Modifier.padding(top = 8.dp), color = Skin.muted, style = MaterialTheme.typography.labelLarge)

private class Ranked(o: JSONObject) {
    val id: String = o.getString("id")
    val title: String = o.getString("title")
    val notes = o.getBoolean("notes")
    val by: String = if (o.getBoolean("mine")) "You" else o.getJSONObject("by").getString("name")
    val about = by + " · " + NumberFormat.getIntegerInstance().format(o.getLong("size")) + (if (notes) " notes" else " people") +
        " · " + DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(o.getLong("at") * 1000))
}

/** Published rankings to choose from. `notes` hears whether the chosen one is of notes. */
@Composable
private fun RankingPick(chosen: String, notes: (Boolean) -> Unit, pick: (Ranked) -> Unit) {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    var list by remember { mutableStateOf<List<Ranked>?>(null) }
    var error by remember { mutableStateOf("") }
    var words by remember { mutableStateOf("") }
    fun read(json: String) {
        val o = JSONObject(json)
        val all = o.getJSONArray("rankings")
        error = o.getString("error")
        list = (0 until all.length()).map { Ranked(all.getJSONObject(it)) }
    }
    LaunchedEffect(Unit) { read(session.core.publishedRankings()) }
    val rankings = list
    val now = rankings?.firstOrNull { it.id == chosen }
    LaunchedEffect(now) { if (now != null) notes(now.notes) }
    if (error.isNotEmpty()) Text(error, color = Skin.danger, style = MaterialTheme.typography.bodySmall)
    if (rankings == null) return Text("Looking for rankings…", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
    if (chosen.isNotEmpty() && now == null && error.isEmpty()) Text("The one this column uses isn't listed anymore.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
    if (rankings.size > 8) OutlinedTextField(words, { words = it }, Modifier.fillMaxWidth(), label = { Text("Find by title or person") }, singleLine = true)
    val shown = rankings.filter { (it.title + " " + it.by).contains(words.trim(), ignoreCase = true) }
    if (shown.isEmpty() && error.isEmpty()) Text("None found.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
    for (r in shown) {
        val on = r.id == chosen
        Column(
            Modifier.fillMaxWidth().border(1.dp, if (on) Skin.accent else Skin.line)
                .selectable(on, role = Role.RadioButton) { pick(r); scope.launch { read(session.core.pickRanking(r.id)) } }
                .padding(horizontal = 12.dp, vertical = 8.dp),
        ) {
            Text(r.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(r.about, color = Skin.muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun split(text: String) = text.split(',', '\n').map { it.trim() }.filter { it.isNotEmpty() }

/**
 * Build a column by hand, or change one's filters: whose posts, what kinds,
 * and what to keep or leave out. `error` shows why the last save was refused.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ColumnFormDialog(start: ColumnForm?, error: String, close: () -> Unit, save: (ColumnForm) -> Unit) {
    val first = start ?: ColumnForm("", "follows", emptyList(), "", listOf(1u.toUShort()), emptyList(), "", "all", false, emptyList(), emptyList(), 0u, "recent", false, false)
    var title by remember { mutableStateOf(first.title) }
    var who by remember { mutableStateOf(first.who) }
    var people by remember { mutableStateOf(first.people.joinToString("\n")) }
    var ranking by remember { mutableStateOf(first.ranking) }
    var kinds by remember { mutableStateOf(first.kinds.map { it.toInt() }.toSet()) }
    var hashtags by remember { mutableStateOf(first.hashtags.joinToString(", ")) }
    var search by remember { mutableStateOf(first.search) }
    var replies by remember { mutableStateOf(first.replies) }
    var mediaOnly by remember { mutableStateOf(first.mediaOnly) }
    var include by remember { mutableStateOf(first.includeWords.joinToString(", ")) }
    var exclude by remember { mutableStateOf(first.excludeWords.joinToString(", ")) }
    var rank by remember { mutableStateOf(first.minRank.toInt()) }
    var sort by remember { mutableStateOf(first.sort) }
    var given by remember { mutableStateOf("") }
    var rankedNotes by remember { mutableStateOf(false) }
    var hideWarned by remember { mutableStateOf(first.hideWarned) }
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize(), color = Skin.bg, contentColor = Skin.text) {
            Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
                Row(Modifier.fillMaxWidth().padding(end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconButton(Icons.close, "Close", onClick = close)
                    Text(if (start == null) "New column" else "Column filters", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
                    Button(onClick = {
                        save(ColumnForm(
                            title, who, split(people), ranking, kinds.map { it.toUShort() }, split(hashtags.replace(' ', ',')), search, replies, mediaOnly,
                            split(include), split(exclude), rank.toUByte(), sort, hideWarned, first.more,
                        ))
                    }) { Text(if (start == null) "Add" else "Save") }
                }
                HorizontalDivider()
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (error.isNotEmpty()) Text(error, color = Skin.danger)
                    if (first.more) Text("This column was built with more than this form shows (on the desktop). Those parts stay as they are.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                    OutlinedTextField(title, { title = it.take(60) }, Modifier.fillMaxWidth(), label = { Text("Name") }, singleLine = true)

                    Label("Whose posts")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Pick("People I follow", who == "follows") { who = "follows" }
                        Pick("People TrustR trusts", who == "trustr") { who = "trustr" }
                        Pick("A published ranking", who == "ranking") { who = "ranking" }
                        Pick("Everyone", who == "everyone") { who = "everyone" }
                        Pick("These people", who == "people") { who = "people" }
                    }
                    if (who == "people") OutlinedTextField(people, { people = it }, Modifier.fillMaxWidth(), label = { Text("Their npubs, one per line") }, minLines = 2)
                    if (who == "trustr") Text("People you don't follow yet. Needs TrustR, in Settings › Web of trust.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                    if (who == "ranking") RankingPick(ranking, { rankedNotes = it }) { r ->
                        // A name you typed stays.
                        if (title.isBlank() || title == given) { title = r.title.take(60); given = title }
                        ranking = r.id
                        // A ranking of notes has an order of its own.
                        sort = if (r.notes) "top" else "recent"
                    }
                    if (who == "everyone") Text("Everyone's posts need a hashtag or search words below.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)

                    Label("What kinds")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        for ((name, set) in KINDS) {
                            val on = set.all { it in kinds }
                            Pick(name, on) { kinds = if (on) kinds - set.toSet() else kinds + set }
                        }
                    }

                    Label("Narrow it")
                    OutlinedTextField(hashtags, { hashtags = it }, Modifier.fillMaxWidth(), label = { Text("Hashtags (any of these)") }, singleLine = true)
                    OutlinedTextField(search, { search = it }, Modifier.fillMaxWidth(), label = { Text("Search words") }, singleLine = true, supportingText = { Text("Asked of your search relays.") })
                    OutlinedTextField(include, { include = it }, Modifier.fillMaxWidth(), label = { Text("Only posts with any of these words") }, singleLine = true)
                    OutlinedTextField(exclude, { exclude = it }, Modifier.fillMaxWidth(), label = { Text("Leave out posts with these words") }, singleLine = true)

                    Label("Replies")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Pick("Show", replies == "all") { replies = "all" }
                        Pick("Hide", replies == "hide") { replies = "hide" }
                        Pick("Only replies", replies == "only") { replies = "only" }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) { Text("Only posts with pictures or video", Modifier.weight(1f)); Switch(mediaOnly, { mediaOnly = it }) }
                    Row(verticalAlignment = Alignment.CenterVertically) { Text("Leave out posts with a content warning", Modifier.weight(1f)); Switch(hideWarned, { hideWarned = it }) }

                    Label("Strangers need a trust score of at least $rank")
                    Slider(rank.toFloat(), { rank = it.toInt() }, valueRange = 0f..100f)

                    Label("Order")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Pick("Newest first", sort == "recent") { sort = "recent" }
                        Pick(if (who == "ranking" && rankedNotes) "The ranking's order" else "Most engagement", sort == "top") { sort = "top" }
                        Pick("Most trusted", sort == "trusted") { sort = "trusted" }
                    }
                }
            }
        }
    }
}
