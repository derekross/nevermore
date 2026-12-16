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
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Article
import uniffi.nm_mobile.ArticleBlock
import uniffi.nm_mobile.Target
import uniffi.nm_mobile.linkTarget
import java.text.DateFormat
import java.util.Date

private fun Color.css() = "#%06x".format(toArgb() and 0xFFFFFF)

/** Open what a `nostr:` link points at; false if there's no screen for it. */
fun Session.openLink(link: String): Boolean {
    when (val to = linkTarget(link)) {
        is Target.Profile -> open(Screen.Profile(to.pubkey))
        is Target.Note -> open(Screen.Thread(to.id))
        is Target.Article -> open(Screen.Article(to.at))
        is Target.Stream -> open(Screen.Stream(to.address))
        is Target.Other -> return false
    }
    return true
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
                    val text = remember(html) {
                        AnnotatedString.fromHtml(html, linkStyle) { link ->
                            val url = (link as? LinkAnnotation.Url)?.url ?: return@fromHtml
                            if (url.startsWith("nostr:")) {
                                if (!session.openLink(url)) context.say("Nevermore can't open that kind of link yet")
                            } else runCatching { browser.openUri(url) }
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
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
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
            ArticleBlocks(a.blocks, pictures)
            if (a.hashtags.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (tag in a.hashtags) Text("#$tag", Modifier.clickable { session.open(Screen.Hashtag(tag)) }, color = Skin.link, style = MaterialTheme.typography.labelLarge)
            }
            HorizontalDivider()
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = { session.open(Screen.Thread(a.id)) }) { Text("Replies and reactions") }
                TextButton(onClick = { context.copy(a.link, "Link copied") }) { Text("Copy link") }
            }
        }
    }
}
