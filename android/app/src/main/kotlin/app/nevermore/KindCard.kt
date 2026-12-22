package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import org.json.JSONArray
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date

private fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else (0 until length()).map { optString(it) }
private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

/**
 * An article: its header picture, title and summary. The same card in the
 * Articles column and in a note that links one. `author`: who wrote it, where
 * the row around the card doesn't already say.
 */
@Composable
fun ArticleCard(title: String, summary: String, image: String, load: Boolean, author: String = "", open: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable(onClickLabel = "read the article", onClick = open).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (load && image.isNotEmpty()) {
            var failed by remember(image) { mutableStateOf(false) }
            if (!failed) {
                AsyncImage(image, null, Modifier.fillMaxWidth().aspectRatio(1 / 0.45f), contentScale = ContentScale.Crop, onError = { failed = true })
            }
        }
        Text(
            if (author.isEmpty()) "Article" else "Article  ·  $author",
            color = Skin.accent, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        // Not found (yet): opening it looks further.
        Text(title.ifEmpty { "Read the article" }, style = MaterialTheme.typography.titleMedium, maxLines = 3, overflow = TextOverflow.Ellipsis)
        if (summary.isNotEmpty()) {
            Text(summary, style = MaterialTheme.typography.bodyMedium, color = Skin.muted, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * A typed card for kinds beyond notes (highlights, articles' cousins, polls,
 * calendar events, listings, repositories…). The shared code decides what
 * the card says (`nm-view`'s `kinds::card`); this draws it.
 */
@Composable
fun KindCard(json: String, autoload: Boolean, id: String = "") {
    val card = remember(json) { runCatching { JSONObject(json) }.getOrNull() } ?: return
    val session = LocalSession.current
    val browser = LocalUriHandler.current
    val type = card.optString("type")
    val quote = card.optString("quote")
    val title = card.optString("title")
    val summary = card.optString("summary")
    if (type == "article") {
        ArticleCard(title, summary, card.optString("image"), autoload || Skin.strangerMedia) { session.open(Screen.Article(id)) }
        return
    }
    Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (title.isNotEmpty()) Text(title, style = MaterialTheme.typography.titleMedium)
        if (quote.isNotEmpty()) {
            // A highlight: the passage, marked down its left side.
            Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(Modifier.width(3.dp).fillMaxHeight().background(Skin.accent))
                Text(quote, style = MaterialTheme.typography.bodyLarge, fontStyle = FontStyle.Italic)
            }
        }
        if (summary.isNotEmpty()) Text(summary, style = MaterialTheme.typography.bodyMedium, color = if (quote.isEmpty()) Skin.text else Skin.muted)
        val image = card.optString("image")
        if (image.isNotEmpty() && autoload) {
            AsyncImage(image, null, Modifier.fillMaxWidth().heightIn(max = 260.dp), contentScale = ContentScale.Crop)
        }
        val options = card.optJSONArray("options").objects()
        if (options.isNotEmpty() && id.isNotEmpty()) PollBox(id, options, card.optBoolean("multi"))
        val start = card.optLong("start")
        if (start > 0) {
            Text(DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(start * 1000)), color = Skin.link, style = MaterialTheme.typography.labelLarge)
        }
        val swatches = card.optJSONArray("swatches").strings()
        if (swatches.isNotEmpty()) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for (hex in swatches) {
                    val colour = runCatching { Color(android.graphics.Color.parseColor(hex)) }.getOrNull() ?: continue
                    Box(Modifier.size(22.dp).background(colour).border(1.dp, Skin.line))
                }
            }
        }
        if (type == "voice") {
            val secs = card.optLong("duration")
            val audio = card.optString("audio")
            if (audio.isNotEmpty()) {
                VoiceCard(audio, remember(json) { card.optJSONArray("waveform").let { w -> if (w == null) emptyList() else (0 until w.length()).map { w.optInt(it) } } }, secs)
            } else {
                Text(if (secs > 0) "Voice note · ${secs / 60}:${"%02d".format(secs % 60)}" else "Voice note", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
            }
        }
        if (type == "calendar" && id.isNotEmpty()) AnswerBox(id)
        val meta = card.optJSONArray("meta").strings().filter { it.isNotEmpty() }
        if (meta.isNotEmpty()) Text(meta.joinToString(" · "), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        val source = card.optString("source")
        if (source.isNotEmpty()) Text(source, color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 1)
        // Streams and rooms open here; the stream's own link stays for the browser.
        val naddr = card.optString("naddr")
        if ((type == "live" || type == "room") && naddr.isNotEmpty()) {
            Text(
                if (type == "live") "Watch" else "Open room",
                Modifier.clickable { session.openLink(naddr) }, color = Skin.link, style = MaterialTheme.typography.labelLarge,
            )
        }
        for (link in card.optJSONArray("links").objects()) {
            val url = link.optString("url")
            val open: (() -> Unit)? = when {
                url.startsWith("thread:") -> ({ session.open(Screen.Thread(url.removePrefix("thread:"))) })
                url.startsWith("profile:") -> ({ session.open(Screen.Profile(url.removePrefix("profile:"))) })
                url.startsWith("https://") -> ({ if (!session.openLink(url)) browser.openUri(url) })
                url.startsWith("article:") -> ({ session.open(Screen.Article(url.removePrefix("article:"))) })
                else -> null
            }
            if (open != null) {
                Text(link.optString("label"), Modifier.clickable(onClick = open), color = Skin.link, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}
