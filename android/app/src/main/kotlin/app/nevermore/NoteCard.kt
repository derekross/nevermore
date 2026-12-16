package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import uniffi.nm_mobile.Inner
import uniffi.nm_mobile.NoteRow
import uniffi.nm_mobile.Piece

/** "now", "5m", "3h", "2d", "6w": how long ago, as the desktop shows it. */
fun age(postedAt: ULong): String {
    val secs = (System.currentTimeMillis() / 1000 - postedAt.toLong()).coerceAtLeast(0)
    return when {
        secs < 60 -> "now"
        secs < 3_600 -> "${secs / 60}m"
        secs < 86_400 -> "${secs / 3_600}h"
        secs < 604_800 -> "${secs / 86_400}d"
        else -> "${secs / 604_800}w"
    }
}

@Composable
private fun noteText(pieces: List<Piece>): AnnotatedString {
    val link = SpanStyle(color = Skin.link)
    val mention = SpanStyle(color = Skin.link, fontWeight = FontWeight.SemiBold)
    return buildAnnotatedString {
        for (piece in pieces) when (piece) {
            is Piece.Text -> append(piece.text)
            is Piece.Break -> append('\n')
            is Piece.Mention -> withStyle(mention) { append("@${piece.name}") }
            is Piece.Reference -> withStyle(link) { append("↗ ${piece.label}") }
            is Piece.Link -> withLink(LinkAnnotation.Url(piece.url, TextLinkStyles(link))) { append(piece.label) }
            is Piece.Hashtag -> withStyle(link) { append("#${piece.tag}") }
            is Piece.Emoji -> append(":${piece.code}:")
        }
    }
}

@Composable
private fun Avatar(row: NoteRow) {
    val shape = CircleShape
    Box(
        Modifier.size(40.dp).clip(shape).background(Skin.raised).border(1.dp, Skin.line, shape),
        contentAlignment = Alignment.Center,
    ) {
        // Pictures load only for you and people you follow, as on the desktop.
        if (row.autoload && row.avatar.isNotEmpty()) {
            AsyncImage(row.avatar, null, Modifier.size(40.dp), contentScale = ContentScale.Crop)
        } else {
            Text(row.author.take(1).uppercase(), color = Skin.muted, fontFamily = Skin.display)
        }
    }
}

@Composable
private fun InnerCard(inner: Inner) {
    Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).padding(10.dp)) {
        if (inner.pubkey.isEmpty()) {
            Text("Loading the note…", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        } else {
            Text(inner.author, style = MaterialTheme.typography.labelMedium, color = Skin.muted)
            Text(inner.text, style = MaterialTheme.typography.bodyMedium, maxLines = 6, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun short(n: UInt): String = if (n == 0u) "" else if (n < 1000u) "$n" else "${n / 1000u}.${(n % 1000u) / 100u}k"

@Composable
fun NoteCard(row: NoteRow) {
    var shown by rememberSaveable(row.key) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (row.repostedBy.isNotEmpty()) {
            Text("${row.repostedBy} reposted", color = Skin.muted, style = MaterialTheme.typography.labelSmall, fontStyle = FontStyle.Italic)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Avatar(row)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(row.author, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelLarge, color = Skin.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val what = if (row.action.isNotEmpty()) " ${row.action}" else ""
                    Text("$what · ${age(row.postedAt)}", style = MaterialTheme.typography.labelMedium, color = Skin.muted, maxLines = 1)
                }
                if (row.replyTo.isNotEmpty()) {
                    Text("replying to ${row.replyTo}", color = Skin.muted, style = MaterialTheme.typography.labelSmall, fontStyle = FontStyle.Italic)
                }
                // Collapsed by a trust or spam filter: say why, show on tap.
                if (row.hidden.isNotEmpty() && !shown) {
                    Text(
                        "${row.hidden}. Tap to show.",
                        Modifier.clickable { shown = true },
                        color = Skin.muted, fontStyle = FontStyle.Italic, style = MaterialTheme.typography.bodyMedium,
                    )
                    return@Column
                }
                if (row.pieces.isNotEmpty()) {
                    Text(noteText(row.pieces), style = MaterialTheme.typography.bodyLarge)
                } else if (row.text.isNotEmpty()) {
                    Text(row.text, style = MaterialTheme.typography.bodyLarge)
                }
                if (row.autoload) {
                    for (url in row.images.take(4)) {
                        AsyncImage(url, null, Modifier.fillMaxWidth().heightIn(max = 420.dp).border(1.dp, Skin.line), contentScale = ContentScale.FillWidth)
                    }
                } else if (row.images.isNotEmpty()) {
                    val n = row.images.size
                    Text(if (n == 1) "1 picture, not loaded (you don't follow them)" else "$n pictures, not loaded (you don't follow them)", color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                }
                if (row.videos.isNotEmpty()) {
                    Text(if (row.videos.size == 1) "▶ Video" else "▶ ${row.videos.size} videos", color = Skin.link, style = MaterialTheme.typography.labelMedium)
                }
                row.context?.let { InnerCard(it) }
                for (quote in row.quotes) InnerCard(quote)
                row.counts?.let { c ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val on = Skin.accent
                        Text("↩ ${short(c.replies)}", Modifier.width(72.dp), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                        Text("⟳ ${short(c.reposts)}", Modifier.width(72.dp), color = if (c.reposted) on else Skin.muted, style = MaterialTheme.typography.labelMedium)
                        Text("♡ ${short(c.reactions)}", Modifier.width(72.dp), color = if (c.mine.isNotEmpty()) on else Skin.muted, style = MaterialTheme.typography.labelMedium)
                        if (c.zapSats > 0u) Text("⚡ ${c.zapSats}", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                        Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}
