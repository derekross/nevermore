package app.nevermore

import android.content.Intent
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
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.fromHtml
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.Clipboard
import androidx.compose.ui.platform.LocalClipboard
import uniffi.nm_mobile.Marked
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Article
import uniffi.nm_mobile.ArticleBlock
import uniffi.nm_mobile.Target
import uniffi.nm_mobile.linkTarget
import java.text.DateFormat
import java.util.Date

private fun Color.css() = "#%06x".format(toArgb() and 0xFFFFFF)

/** Open what a `nostr:` or njump link, or a live stream's page, points at; false if there's no screen for it. */
fun Session.openLink(link: String): Boolean {
    when (val to = linkTarget(link)) {
        is Target.Profile -> open(Screen.Profile(to.pubkey))
        is Target.Note -> {
            // It may be on relays that aren't yours: the link says which.
            scope.launch { runCatching { core.fetchLink(link) } }
            open(Screen.Thread(to.id))
        }
        is Target.Article -> open(Screen.Article(to.at))
        is Target.Stream -> open(Screen.Stream(to.address))
        is Target.Other -> return false
    }
    return true
}

/**
 * The clipboard as the article reader sees it: copying still copies, and
 * also tells the reader what was copied, so that passage can be highlighted.
 * (A selection's text can't be read any other way.)
 */
private class Noticing(val real: Clipboard, val copied: (String) -> Unit) : Clipboard {
    override val nativeClipboard get() = real.nativeClipboard
    override suspend fun getClipEntry() = real.getClipEntry()
    override suspend fun setClipEntry(clipEntry: ClipEntry?) {
        real.setClipEntry(clipEntry)
        clipEntry?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString()?.trim()?.takeIf { it.isNotEmpty() }?.let(copied)
    }
}

/** An article's text and pictures, in order. */
@Composable
fun ArticleBlocks(blocks: List<ArticleBlock>, pictures: Boolean) {
    val session = LocalSession.current
    val context = LocalContext.current
    val browser = LocalUriHandler.current
    val linkStyle = TextLinkStyles(SpanStyle(color = Skin.link))
    SelectionContainer {
        Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
            for (block in blocks) when (block) {
                is ArticleBlock.Html -> {
                    val html = block.html.replace("#010203", Skin.link.css()).replace("#888888", Skin.muted.css())
                        .replace("#0b0c0d", lerp(Skin.bg, Skin.accent, 0.38f).css())
                    val text = remember(html) {
                        AnnotatedString.fromHtml(html, linkStyle) { link ->
                            val url = (link as? LinkAnnotation.Url)?.url ?: return@fromHtml
                            if (url.startsWith("nostr:")) {
                                if (!session.openLink(url)) context.say("Nevermore can't open that kind of link yet")
                            } else if (!session.openLink(url)) runCatching { browser.openUri(url) }
                        }
                    }
                    Text(text, style = MaterialTheme.typography.bodyLarge)
                }
                is ArticleBlock.Image -> if (pictures) {
                    AsyncImage(block.url, block.alt.ifEmpty { null }, Modifier.fillMaxWidth(), contentScale = ContentScale.FillWidth)
                } else if (block.alt.isNotEmpty()) {
                    Text("[Picture: ${block.alt}]", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                }
            }
        }
    }
}

/** An article, for reading. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ArticleScreen(at: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    val browser = LocalUriHandler.current
    var article by remember(at) { mutableStateOf<Article?>(null) }
    var error by remember(at) { mutableStateOf("") }
    var showPictures by remember(at) { mutableStateOf(false) }
    var marked by remember(at) { mutableStateOf<Marked?>(null) }
    var round by remember(at) { mutableIntStateOf(0) }
    // What was last copied from the article: offered for highlighting.
    var copied by remember(at) { mutableStateOf("") }
    val real = LocalClipboard.current
    val clipboard = remember(real) { Noticing(real) { copied = it } }
    // The passage about to be highlighted (asks for a comment first).
    var passage by remember { mutableStateOf("") }
    var comment by remember { mutableStateOf("") }
    LaunchedEffect(at, round) { marked = runCatching { session.core.articleHighlights(at) }.getOrNull() ?: marked }
    LaunchedEffect(at) {
        try {
            article = session.core.article(at)
            if (session.bookmarks == null) session.bookmarks = runCatching { session.core.bookmarks().toSet() }.getOrNull()
        } catch (e: Exception) {
            error = e.said("Couldn't open that article")
        }
    }
    val a = article
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text("Article", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (a != null) {
                val saved = session.bookmarks?.contains(a.id) == true
                TextButton(onClick = {
                    session.scope.launch {
                        runCatching { session.core.setBookmarked(a.id, !saved) }
                            .onSuccess { session.bookmarks = (session.bookmarks ?: emptySet()).let { if (saved) it - a.id else it + a.id } }
                            .onFailure { context.say(it.said("That didn't save")) }
                    }
                }) { Text(if (saved) "Saved" else "Read later") }
                if (a.mine) TextButton(onClick = { session.open(Screen.WriteArticle(a.address)) }) { Text("Edit") }
                TextButton(onClick = {
                    context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, a.web), null))
                }) { Text("Share") }
            }
        }
        HorizontalDivider()
        if (a == null) {
            Text(if (error.isEmpty()) "Finding the article…" else error, Modifier.padding(20.dp), color = if (error.isEmpty()) Skin.muted else Skin.danger)
            return@Column
        }
        val pictures = a.trusted || Skin.strangerMedia || showPictures
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (a.image.isNotEmpty() && pictures) {
                AsyncImage(a.image, null, Modifier.fillMaxWidth(), contentScale = ContentScale.FillWidth)
            }
            Text(a.title, style = MaterialTheme.typography.displaySmall)
            if (a.summary.isNotEmpty()) Text(a.summary, color = Skin.muted, style = MaterialTheme.typography.bodyLarge)
            Row(Modifier.clickable { session.open(Screen.Profile(a.pubkey)) }, verticalAlignment = Alignment.CenterVertically) {
                Text(a.author, color = Skin.link, style = MaterialTheme.typography.titleSmall)
                Text(
                    "  ·  ${DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(a.published.toLong() * 1000))}  ·  ${a.minutes} min read",
                    color = Skin.muted, style = MaterialTheme.typography.labelMedium,
                )
            }
            if (!pictures && (a.image.isNotEmpty() || a.blocks.any { it is ArticleBlock.Image })) {
                Text("Show pictures", Modifier.clickable { showPictures = true }, color = Skin.link, style = MaterialTheme.typography.labelLarge)
            }
            HorizontalDivider()
            CompositionLocalProvider(LocalClipboard provides clipboard) { ArticleBlocks(marked?.blocks ?: a.blocks, pictures) }
            if (a.hashtags.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (tag in a.hashtags) Text("#$tag", Modifier.clickable { session.open(Screen.Hashtag(tag)) }, color = Skin.link, style = MaterialTheme.typography.labelLarge)
            }
            val passages = marked?.passages ?: emptyList()
            if (passages.isNotEmpty()) {
                HorizontalDivider()
                Text("Highlights", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
                for (h in passages) Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.width(3.dp).fillMaxHeight().background(Skin.accent))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(h.text, style = MaterialTheme.typography.bodyMedium)
                        if (h.comment.isNotEmpty()) Text(h.comment, color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(if (h.mine) "You" else h.name, Modifier.clickable { session.open(Screen.Profile(h.pubkey)) }, color = Skin.link, style = MaterialTheme.typography.labelMedium)
                            if (h.mine) Text("  ·  Remove", Modifier.clickable {
                                session.scope.launch {
                                    runCatching { session.core.deleteOwn(h.id) }.onFailure { context.say(it.said("That didn't go through")) }
                                    round++
                                }
                            }, color = Skin.danger, style = MaterialTheme.typography.labelMedium)
                        }
                    }
                }
            }
            HorizontalDivider()
            Text("To highlight a passage, select it and tap Copy.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = { session.open(Screen.Thread(a.id)) }) { Text("Replies and reactions") }
                TextButton(onClick = { context.copy(a.link, "Link copied") }) { Text("Copy link") }
            }
        }
        // Something was just copied from the text: highlight it?
        if (copied.isNotEmpty()) {
            HorizontalDivider()
            Row(Modifier.fillMaxWidth().background(Skin.raised).padding(start = 16.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Copied.", Modifier.weight(1f), color = Skin.muted)
                TextButton(onClick = { passage = copied; comment = ""; copied = "" }) { Text("Highlight it") }
                TextButton(onClick = { copied = "" }) { Text("Dismiss") }
            }
        }
    }
    if (passage.isNotEmpty() && a != null) AlertDialog(
        onDismissRequest = { passage = "" },
        title = { Text("Highlight") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(passage, Modifier.heightIn(max = 180.dp).verticalScroll(rememberScrollState()), style = MaterialTheme.typography.bodyMedium)
                OutlinedTextField(comment, { comment = it.take(500) }, label = { Text("A comment (optional)") }, maxLines = 4)
                Text("Highlights are public.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val text = passage
                passage = ""
                session.scope.launch {
                    runCatching { session.core.highlight(at, text, comment) }
                        .onSuccess { context.say("Highlighted"); round++ }
                        .onFailure { context.say(it.said("That didn't go through")) }
                }
            }) { Text("Highlight") }
        },
        dismissButton = { TextButton(onClick = { passage = "" }) { Text("Cancel") } },
    )
}
