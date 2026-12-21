package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date
import java.util.TimeZone

private fun JSONArray.items(): List<JSONObject> = (0 until length()).mapNotNull { optJSONObject(it) }

/**
 * A dashboard column: people to follow, live now, your week, trending, read
 * later, saved searches. The shared code works the data out
 * (`nm-view`'s `widgets::compute`); this draws it.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun WidgetPage(kind: String, top: Dp = 0.dp) {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    var data by remember(kind) { mutableStateOf<Any?>(null) }
    var error by remember(kind) { mutableStateOf("") }
    var busy by remember(kind) { mutableStateOf(true) }
    var round by remember(kind) { mutableIntStateOf(0) }

    LaunchedEffect(kind, round) {
        if (kind == "summary") {
            busy = false
            return@LaunchedEffect
        }
        busy = true
        error = ""
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L
        // Names may still be arriving: ask again a few times while anyone
        // is shown by key.
        for (wait in listOf(0L, 3L, 8L, 15L)) {
            delay(wait * 1000)
            try {
                val json = session.core.widget(kind, offset)
                data = if (json.startsWith("[")) JSONArray(json) else JSONObject(json)
                busy = false
                if (!json.contains("\"name\":\"npub1")) break
            } catch (e: Exception) {
                error = e.said("Couldn't load this")
                busy = false
                break
            }
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(top = top).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (kind == "summary") {
            Note("The summary is written by Lenore, the assistant, which runs on the desktop app.")
            return@Column
        }
        if (busy && data == null) Note("Loading…")
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        val list = (data as? JSONArray)?.items() ?: emptyList()
        val map = data as? JSONObject
        when (kind) {
            "people" -> {
                for (p in list) {
                    val pubkey = p.optString("pubkey")
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(
                            Modifier.weight(1f).clickable { session.open(Screen.Profile(pubkey)) },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Face(p, p.optBoolean("media") || Skin.strangerMedia)
                            Column {
                                Text(p.optString("name"), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val n = p.optInt("followed_by")
                                Note(if (n == 1) "Followed by 1 person you follow" else "Followed by $n people you follow")
                            }
                        }
                        TextButton(onClick = {
                            // Gone at once; the saved list keeps them gone.
                            data = JSONArray(list.filter { it.optString("pubkey") != pubkey })
                            scope.launch { runCatching { session.core.hideSuggestion(pubkey) }.onFailure { error = it.said("Couldn't save that") } }
                        }) { Text("Hide") }
                    }
                }
                if (!busy && list.isEmpty()) Note("No suggestions yet. They come from who the people you follow follow.")
            }
            "live" -> {
                val now = list.filter { !it.optBoolean("planned") }
                val later = list.filter { it.optBoolean("planned") }
                for (l in now) Live(l)
                if (!busy && now.isEmpty()) Note("Nobody in your network is live right now.")
                if (later.isNotEmpty()) {
                    Text("Coming up", style = MaterialTheme.typography.titleSmall, color = Skin.muted)
                    for (l in later) Live(l)
                }
            }
            "stats" -> if (map != null) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    for ((key, label) in listOf("notes" to "notes", "replies" to "replies", "reactions" to "likes", "reposts" to "reposts", "zaps" to "zaps", "sats" to "sats")) {
                        Column {
                            Text("${map.optLong(key)}", style = MaterialTheme.typography.headlineSmall)
                            Note(label)
                        }
                    }
                }
                val days = map.optJSONArray("days")?.items() ?: emptyList()
                if (days.isNotEmpty()) Week(days)
                val best = map.optJSONObject("best")
                if (best != null) {
                    Note("Your most popular post this week:")
                    Text(
                        best.optString("text"),
                        Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable { session.open(Screen.Thread(best.optString("id"))) }.padding(12.dp),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
            "trending" -> if (map != null) {
                val tags = map.optJSONArray("hashtags")
                val notes = map.optJSONArray("notes")?.items() ?: emptyList()
                if (tags != null && tags.length() > 0) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (i in 0 until tags.length()) {
                            val pair = tags.optJSONArray(i) ?: continue
                            val tag = pair.optString(0)
                            Text(
                                "#$tag  ${pair.optInt(1)}",
                                Modifier.border(1.dp, Skin.line).clickable { session.open(Screen.Hashtag(tag)) }.padding(horizontal = 10.dp, vertical = 6.dp),
                                color = Skin.link,
                                style = MaterialTheme.typography.labelLarge,
                            )
                        }
                    }
                }
                for (n in notes) Mention(n.optJSONObject("by"), n.optString("text"), n.optBoolean("trusted")) { session.open(Screen.Thread(n.optString("id"))) }
                if (!busy && notes.isEmpty() && (tags == null || tags.length() == 0)) Note("Nothing is trending among the people you follow yet.")
            }
            "readlater" -> {
                for (a in list) {
                    Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable { session.open(Screen.Article(a.optString("id"))) }.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(a.optString("title"), style = MaterialTheme.typography.titleMedium)
                        if (a.optString("summary").isNotEmpty()) Text(a.optString("summary"), style = MaterialTheme.typography.bodyMedium, color = Skin.muted)
                        Note("${a.optJSONObject("by")?.optString("name") ?: ""} · ${a.optInt("minutes")} min read")
                    }
                }
                if (!busy && list.isEmpty()) Note("Bookmark an article and it shows up here.")
            }
            "searches" -> {
                for (s in list) {
                    Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(s.optString("query"), Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
                            Note("${s.optInt("today")} today")
                        }
                        val newest = s.optJSONObject("newest")
                        if (newest != null) {
                            Text(
                                "${newest.optJSONObject("by")?.optString("name") ?: ""}: ${newest.optString("text")}",
                                Modifier.clickable { session.open(Screen.Thread(newest.optString("id"))) },
                                style = MaterialTheme.typography.bodyMedium,
                                color = Skin.muted,
                            )
                        }
                    }
                }
                if (!busy && list.isEmpty()) Note("Add a search column and it's counted here.")
            }
            else -> Note("This column isn't on the phone yet.")
        }
        if (kind != "summary") TextButton(onClick = { round++ }, enabled = !busy) { Text(if (busy) "Working…" else "Refresh") }
    }
}

@Composable
private fun Note(text: String) = Text(text, color = Skin.muted, style = MaterialTheme.typography.labelMedium)

/** Someone's picture (only loaded for people you follow), or their initial. */
@Composable
private fun Face(person: JSONObject?, load: Boolean) {
    val picture = person?.optString("picture") ?: ""
    Box(Modifier.size(40.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
        if (picture.isNotEmpty() && load) {
            AsyncImage(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else {
            Text((person?.optString("name") ?: "?").take(1).uppercase(), color = Skin.muted)
        }
    }
}

@Composable
private fun Mention(by: JSONObject?, text: String, trusted: Boolean, open: () -> Unit) {
    Row(Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable(onClick = open).padding(12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Face(by, trusted)
        Column {
            Text(by?.optString("name") ?: "", style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(text, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** A stream or an audio room. (Watching and joining come later.) */
@Composable
private fun Live(l: JSONObject) {
    val session = LocalSession.current
    val host = l.optJSONObject("host")
    Row(
        Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable { session.open(Screen.Stream(l.optString("address"))) }.padding(12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Face(host, host?.optBoolean("followed") == true)
        Column {
            Text(l.optString("title").ifEmpty { if (l.optBoolean("room")) "Audio room" else "Live stream" }, style = MaterialTheme.typography.titleSmall)
            val starts = l.optLong("starts")
            val detail = buildList {
                add(host?.optString("name") ?: "")
                add(if (l.optBoolean("room")) "audio room" else "stream")
                if (l.optBoolean("planned") && starts > 0) add(DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(starts * 1000)))
                else if (l.optInt("viewers") > 0) add("${l.optInt("viewers")} here")
            }
            Note(detail.filter { it.isNotEmpty() }.joinToString(" · "))
        }
    }
}

/** Seven days of activity as bars, oldest first, today last. */
@Composable
private fun Week(days: List<JSONObject>) {
    val totals = days.map { it.optInt("notes") + it.optInt("replies") + it.optInt("reactions") + it.optInt("reposts") + it.optInt("zaps") }
    val top = (totals.maxOrNull() ?: 0).coerceAtLeast(1)
    Row(Modifier.fillMaxWidth().height(90.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.Bottom) {
        for (t in totals) {
            Box(Modifier.weight(1f).height((4 + 86 * t / top).dp).background(if (t == 0) Skin.line else Skin.accent))
        }
    }
}
