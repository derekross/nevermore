package app.nevermore

import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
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
private fun noteText(pieces: List<Piece>, session: Session): AnnotatedString {
    val colour = Skin.link
    val browser = androidx.compose.ui.platform.LocalUriHandler.current
    // Built once for a note (and again if the theme changes), not at every redraw.
    return remember(pieces, colour, session, browser) { styled(pieces, session, colour, browser) }
}

private fun styled(pieces: List<Piece>, session: Session, colour: androidx.compose.ui.graphics.Color, browser: androidx.compose.ui.platform.UriHandler): AnnotatedString {
    val link = SpanStyle(color = colour)
    val mention = SpanStyle(color = colour, fontWeight = FontWeight.SemiBold)
    return buildAnnotatedString {
        for (piece in pieces) when (piece) {
            is Piece.Text -> append(piece.text)
            is Piece.Break -> append('\n')
            is Piece.Mention -> withLink(
                LinkAnnotation.Clickable("mention", TextLinkStyles(mention)) { session.open(Screen.Profile(piece.pubkey)) },
            ) { append("@${piece.name}") }
            is Piece.Reference -> withLink(
                LinkAnnotation.Clickable("reference", TextLinkStyles(link)) { session.openLink(piece.bech32) },
            ) { append("↗ ${piece.label}") }
            // A live stream's page opens here; other pages in the browser.
            is Piece.Link -> withLink(
                LinkAnnotation.Url(piece.url, TextLinkStyles(link)) { if (!session.openLink(piece.url)) runCatching { browser.openUri(piece.url) } },
            ) { append(piece.label) }
            is Piece.Hashtag -> withLink(
                LinkAnnotation.Clickable("hashtag", TextLinkStyles(link)) { session.open(Screen.Hashtag(piece.tag)) },
            ) { append("#${piece.tag}") }
            is Piece.Emoji -> append(":${piece.code}:")
        }
    }
}

@Composable
private fun Avatar(row: NoteRow, onClick: () -> Unit) {
    val shape = CircleShape
    Box(
        Modifier.size(40.dp).clip(shape).clickable(onClickLabel = "open their profile", onClick = onClick)
            .semantics { contentDescription = "${row.author}'s profile" }.background(Skin.raised).border(1.dp, Skin.line, shape),
        contentAlignment = Alignment.Center,
    ) {
        // Pictures load only for you and people you follow, unless you chose
        // to load them from everyone (Settings › Media), as on the desktop.
        if ((row.autoload || Skin.strangerMedia) && row.avatar.isNotEmpty()) {
            AsyncImage(row.avatar, null, Modifier.size(40.dp), contentScale = ContentScale.Crop)
        } else {
            Text(row.author.take(1).uppercase(), color = Skin.muted, fontFamily = Skin.display)
        }
    }
}

@Composable
private fun InnerCard(inner: Inner) {
    val session = LocalSession.current
    Column(
        Modifier.fillMaxWidth().border(1.dp, Skin.line)
            .clickable(enabled = inner.pubkey.isNotEmpty()) { session.open(Screen.Thread(inner.id)) }
            .padding(10.dp),
    ) {
        if (inner.pubkey.isEmpty()) {
            Text("Loading the note…", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        } else {
            Text(inner.author, style = MaterialTheme.typography.labelMedium, color = Skin.muted)
            Text(inner.text, style = MaterialTheme.typography.bodyMedium, maxLines = 6, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * What a like, zap or reply is about: a short excerpt under a bar, above the
 * reply (conversation order). "Your note" when it's yours.
 */
@Composable
private fun ContextNote(inner: Inner) {
    val session = LocalSession.current
    val bar = Skin.line
    Column(
        Modifier.fillMaxWidth().padding(vertical = 4.dp)
            .clickable(enabled = inner.pubkey.isNotEmpty()) { session.open(Screen.Thread(inner.id)) }
            .drawBehind { drawRect(bar, size = Size(2.dp.toPx(), size.height)) }
            .padding(start = 12.dp, top = 2.dp, bottom = 2.dp),
    ) {
        if (inner.pubkey.isEmpty()) {
            Text("Loading the note…", color = Skin.muted, style = MaterialTheme.typography.labelSmall)
        } else {
            Text(if (inner.pubkey == session.account) "Your note" else inner.author, style = MaterialTheme.typography.labelSmall, color = Skin.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (inner.text.isNotEmpty()) {
                Text(inner.text, style = MaterialTheme.typography.bodyMedium, color = Skin.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

private fun short(n: UInt): String = if (n == 0u) "" else if (n < 1000u) "$n" else "${n / 1000u}.${(n % 1000u) / 100u}k"

/** One of the buttons under a note. */
@Composable
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun RowScope.Act(icon: String, label: String, count: String, on: Boolean, enabled: Boolean, onLong: (() -> Unit)? = null, emoji: String = "", picture: String = "", done: String = "", onClick: () -> Unit) {
    Row(
        // An equal share of the row each: a fixed width left the last one
        // (Zap) with what remained, which on a narrow phone was very little.
        Modifier.weight(1f).clip(CircleShape)
            .combinedClickable(enabled = enabled, onLongClick = onLong, onLongClickLabel = if (onLong != null) "choose another reaction" else null, onClick = onClick)
            .semantics {
                contentDescription = if (count.isEmpty()) label else "$label, $count"
                // Not by colour alone: "liked", "reposted".
                if (on && done.isNotEmpty()) stateDescription = done
            }
            .padding(vertical = 10.dp, horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Your own reaction shows as the emoji you used.
        if (picture.isNotEmpty()) AsyncImage(picture, null, Modifier.size(23.dp), contentScale = ContentScale.Fit)
        else if (emoji.isNotEmpty()) Text(emoji, style = MaterialTheme.typography.titleMedium)
        else Icon(icon, if (on) Skin.accent else Skin.muted, 23.dp, filled = on && icon == Glyph.heart)
        if (count.isNotEmpty()) {
            Text(" $count", color = if (on) Skin.accent else Skin.muted, style = MaterialTheme.typography.labelLarge)
        }
    }
}

/**
 * A row of a column. `refresh` re-reads the note's counts after you act on
 * it. Until they arrive, what you just did shows at once.
 */
@Composable
fun NoteCard(row: NoteRow, showContext: Boolean = true, refresh: () -> Unit = {}) {
    val session = LocalSession.current
    var shown by rememberSaveable(row.key) { mutableStateOf(false) }
    var loadMedia by rememberSaveable(row.key) { mutableStateOf(false) }
    // What you did here before the counts caught up: null = as counts say.
    // What you just reacted with ("" = took it back), until the counts catch up.
    var liked by remember(row.key) { mutableStateOf<String?>(null) }
    var reposted by remember(row.key) { mutableStateOf(false) }
    var asking by remember(row.key) { mutableStateOf(false) }
    var zapping by remember(row.key) { mutableStateOf(false) }
    var reacting by remember(row.key) { mutableStateOf(false) }
    var failed by remember(row.key) { mutableStateOf("") }
    val live = row.id.isNotEmpty()
    // An article opens for reading; its replies are a tap away from there.
    val openThread = { if (live) session.open(if (row.kind.toInt() == 30023) Screen.Article(row.id) else Screen.Thread(row.id)) }
    val openAuthor = { session.open(Screen.Profile(row.pubkey)) }

    Column(
        Modifier.fillMaxWidth().clickable(enabled = live, onClick = openThread).padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 4.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (row.repostedBy.isNotEmpty()) {
            Text("${row.repostedBy} reposted", color = Skin.muted, style = MaterialTheme.typography.labelSmall, fontStyle = FontStyle.Italic)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Avatar(row, openAuthor)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                  Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        row.author, Modifier.weight(1f, fill = false).clickable(onClick = openAuthor),
                        style = MaterialTheme.typography.labelLarge, color = Skin.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    val what = if (row.action.isNotEmpty()) " ${row.action}" else ""
                    val mined = row.pow.toInt().takeIf { it > 0 && it >= (session.prefs?.powBadgeMin?.toInt() ?: 16).coerceAtLeast(1) }
                    Text("$what · ${age(row.postedAt)}" + (mined?.let { "  ·  ⛏ $it" } ?: ""), style = MaterialTheme.typography.labelMedium, color = Skin.muted, maxLines = 1)
                  }
                    if (live) NoteMenu(row, refresh)
                }
                if (row.replyTo.isNotEmpty()) {
                    Text("replying to ${row.replyTo}", color = Skin.muted, style = MaterialTheme.typography.labelSmall, fontStyle = FontStyle.Italic)
                }
                // Collapsed by a trust or spam filter: say why, show on tap.
                if (row.hidden.isNotEmpty() && !shown) {
                    Text(
                        "${row.hidden}. Tap to show.",
                        Modifier.clickable { shown = true }.padding(bottom = 8.dp),
                        color = Skin.muted, fontStyle = FontStyle.Italic, style = MaterialTheme.typography.bodyMedium,
                    )
                    return@Column
                }
                // What it answers, above it. A thread already shows that note.
                if (showContext) row.context?.let { ContextNote(it) }
                if (row.pieces.isNotEmpty()) {
                    Text(noteText(row.pieces, session), style = MaterialTheme.typography.bodyLarge)
                } else if (!row.parsed && row.card.isEmpty() && row.text.isNotEmpty()) {
                    // Not a note: its name or description. (A note that is only a picture has no text.)
                    Text(row.text, style = MaterialTheme.typography.bodyLarge)
                }
                // Kinds beyond notes are drawn as a card.
                if (row.card.isNotEmpty()) KindCard(row.card, row.autoload, if (live) row.id else "")
                if (row.autoload || loadMedia || Skin.strangerMedia) {
                    Pictures(row.images, row.shapes)
                    // The first link's card, when there's no picture or video saying it already.
                    // (A song or an episode always gets its card: it's a player.)
                    if (row.link.isNotEmpty() && row.card.isEmpty() && (row.linkPlays || (row.images.isEmpty() && row.videos.isEmpty()))) LinkCard(row.link)
                } else if (row.images.isNotEmpty()) {
                    val n = row.images.size
                    // Loading a stranger's picture tells their server you're here: it's your call.
                    Text(
                        (if (n == 1) "1 picture" else "$n pictures") + " from someone you don't follow. Tap to load.",
                        Modifier.clickable { loadMedia = true }, color = Skin.link, style = MaterialTheme.typography.labelMedium,
                    )
                }
                // Videos from people you follow can start by themselves (Settings › Media).
                // One that doesn't shows its first frame, where the author's media loads without asking.
                for ((i, url) in row.videos.take(2).withIndex()) Video(
                    url, start = row.autoload && Skin.autoplayVideos, shape = row.videoShapes.getOrElse(i) { 0f },
                    preview = row.autoload || Skin.strangerMedia,
                )
                for (invoice in row.invoices.take(2)) InvoiceCard(invoice)
                for (quote in row.quotes) InnerCard(quote)
                for (a in row.articles) {
                    ArticleCard(a.title, a.summary, a.image, a.load || Skin.strangerMedia, a.author) { session.open(Screen.Article(a.at)) }
                }
                if (failed.isNotEmpty()) Text(failed, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.labelSmall)
                // Notes and comments can be answered, reposted and liked.
                if (live && row.action.isEmpty()) {
                    val c = row.counts
                    val mine = c?.mine?.isNotEmpty() == true
                    val reaction = liked ?: c?.mine ?: ""
                    val isLiked = reaction.isNotEmpty()
                    // A plain like is the heart; a custom emoji (":name:") is its
                    // picture, or the heart if that isn't known.
                    val picture = if (liked == null) c?.mineImage ?: "" else ""
                    val emoji = reaction.takeIf { it != "+" && !it.startsWith(":") } ?: ""
                    val likes = (c?.reactions ?: 0u).toInt() + (if (isLiked) 1 else 0) - (if (mine) 1 else 0)
                    val isReposted = reposted || c?.reposted == true
                    val reposts = (c?.reposts ?: 0u).toInt() + (if (reposted && c?.reposted != true) 1 else 0)
                    // The counts caught up with what you did.
                    LaunchedEffect(c?.mine) { if (liked == (c?.mine ?: "")) liked = null }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Act(Glyph.reply, "Reply", short((c?.replies ?: 0u)), false, true) { session.open(Screen.Write(row.ref())) }
                        Act(Glyph.repost, "Repost", short(reposts.toUInt()), isReposted, !isReposted, done = "reposted") { asking = true }
                        // Hold for other reactions.
                        Act(Glyph.heart, "Like", short(likes.coerceAtLeast(0).toUInt()), isLiked, true, onLong = { reacting = true }, emoji = emoji, picture = picture, done = "liked") {
                            val like = !isLiked
                            // A tap sends your first reaction (Settings › Posting & alerts).
                            val first = session.prefs?.reactions?.firstOrNull() ?: "+"
                            liked = if (like) first else ""
                            failed = ""
                            session.scope.launch {
                                try {
                                    if (like) session.core.react(row.id, first) else c?.mineId?.takeIf { it.isNotEmpty() }?.let { session.core.unreact(it) }
                                    refresh()
                                } catch (e: Exception) {
                                    liked = null
                                    failed = e.said("That didn't go through")
                                }
                            }
                        }
                        Act(Glyph.zap, "Zap", short((c?.zapSats ?: 0u).coerceAtMost(UInt.MAX_VALUE.toULong()).toUInt()), false, true) { zapping = true }
                        if (reacting) ReactionPicker({ reacting = false }) { emoji ->
                            reacting = false
                            liked = emoji
                            session.scope.launch {
                                runCatching { session.core.react(row.id, emoji) }.onFailure { liked = null; failed = it.said("That didn't go through") }
                                refresh()
                            }
                        }
                    }
                } else {
                    Box(Modifier.padding(bottom = 4.dp))
                }
            }
        }
    }
    if (zapping) ZapDialog(row.pubkey, row.author, row.id, { zapping = false }, refresh)
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text("Repost this note?") },
            text = { Text("Your followers will see it from ${row.author}.") },
            confirmButton = {
                TextButton(onClick = {
                    asking = false
                    reposted = true
                    failed = ""
                    session.scope.launch {
                        try {
                            session.core.repost(row.id)
                            refresh()
                        } catch (e: Exception) {
                            reposted = false
                            failed = e.said("The repost didn't go through")
                        }
                    }
                }) { Text("Repost") }
            },
            dismissButton = {
                Row {
                    TextButton(onClick = { asking = false }) { Text("Cancel") }
                    // Say something about it instead: your post, with theirs under it.
                    TextButton(onClick = { asking = false; session.open(Screen.Write(null, quote = row.ref())) }) { Text("Quote") }
                }
            },
        )
    }
}
