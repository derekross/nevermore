package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import uniffi.nm_mobile.Doer
import uniffi.nm_mobile.NoteRow
import uniffi.nm_mobile.NoticeBar
import uniffi.nm_mobile.NoticeCard

/** "950", "2.1k", "23k", "1.2M" */
private fun brief(n: Long): String = when {
    n >= 1_000_000 -> "${n / 1_000_000}.${n % 1_000_000 / 100_000}M"
    n >= 10_000 -> "${n / 1_000}k"
    n >= 1_000 -> "${n / 1_000}.${n % 1_000 / 100}k"
    else -> "$n"
}

/** A swipe along the sorts ends there: what's left of it doesn't turn to the next column. */
private val ownSwipe = object : NestedScrollConnection {
    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource) = Offset(available.x, 0f)
    override suspend fun onPostFling(consumed: Velocity, available: Velocity) = Velocity(available.x, 0f)
}

/** Over the notifications: the last 24 hours by sort. Tap one to see only that, again for everything. */
@Composable
fun NoticeBarRow(bar: NoticeBar, pick: (String) -> Unit) {
    val sorts = listOf(
        Triple("all", "All", ""),
        Triple("replies", "Replies", count(bar.replies)),
        Triple("mentions", "Mentions", count(bar.mentions)),
        Triple("reactions", "Reactions", count(bar.reactions)),
        Triple("zaps", "Zaps", if (bar.sats > 0uL) " ⚡${brief(bar.sats.toLong())}" else count(bar.zaps)),
    )
    val base = MaterialTheme.typography.labelLarge
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val fit = remember(sorts, maxWidth, base, density) {
            // A little to spare, for rounding.
            val room = with(density) { (maxWidth - 28.dp - 4.dp * (sorts.size - 1) - 5.dp).toPx() }
            fun pad(size: Int, numbers: Boolean): Dp {
                val text = sorts.sumOf { (_, label, number) ->
                    measurer.measure(if (numbers) label + number else label, base.copy(fontSize = size.sp), maxLines = 1).size.width
                }
                return with(density) { ((room - text) / (sorts.size * 2)).toDp() }.coerceAtMost(11.dp)
            }
            NoticeFit.choices.firstNotNullOfOrNull { (size, numbers) -> pad(size, numbers).takeIf { it >= 4.dp }?.let { NoticeFit(size, numbers, it, false) } }
                ?: NoticeFit(12, true, 8.dp, true)
        }
        Row(
            Modifier.fillMaxWidth().then(if (fit.swipes) Modifier.nestedScroll(ownSwipe).horizontalScroll(rememberScrollState()) else Modifier)
                .padding(horizontal = 14.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for ((key, label, number) in sorts) {
                val on = bar.filter == key
                // The tap area is taller than the chip drawn in it.
                Box(
                    Modifier.selectable(on, role = Role.Tab) { pick(if (on) "all" else key) }.padding(vertical = 7.dp)
                        .clip(MaterialTheme.shapes.small)
                        .background(if (on) Skin.accent else Skin.bg)
                        .border(1.dp, if (on) Skin.accent else Skin.line, MaterialTheme.shapes.small)
                        .padding(horizontal = fit.pad, vertical = 8.dp),
                ) {
                    Text(
                        if (fit.numbers) label + number else label,
                        Modifier.semantics { contentDescription = label + number },
                        color = if (on) Skin.onAccent else Skin.text, style = base.copy(fontSize = fit.size.sp), maxLines = 1, softWrap = false,
                    )
                }
            }
        }
    }
}

/**
 * How the sorts fit on one row: smaller text first, then no numbers. Only when
 * even that is too wide (very large system text) does the row swipe.
 */
private class NoticeFit(val size: Int, val numbers: Boolean, val pad: Dp, val swipes: Boolean) {
    companion object {
        val choices = listOf(15 to true, 14 to true, 13 to true, 12 to true, 11 to true, 13 to false, 12 to false, 11 to false)
    }
}

private fun count(n: UInt) = if (n == 0u) "" else " ${brief(n.toLong())}"

/** The line between what's new and what you had seen. */
@Composable
fun EarlierLine() {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("Earlier", color = Skin.link, style = MaterialTheme.typography.labelMedium)
        HorizontalDivider(Modifier.weight(1f), color = Skin.accent)
    }
}

@Composable
private fun Face(who: Doer, size: Dp, modifier: Modifier = Modifier) {
    val session = LocalSession.current
    Box(
        modifier.size(size).clip(CircleShape).background(Skin.raised).border(1.dp, Skin.bg, CircleShape)
            .clickable { session.open(Screen.Profile(who.pubkey)) }
            .semantics { contentDescription = "${who.name}'s profile" },
        contentAlignment = Alignment.Center,
    ) {
        if ((who.autoload || Skin.strangerMedia) && who.avatar.isNotEmpty()) {
            AsyncImage(who.avatar, null, Modifier.size(size), contentScale = ContentScale.Crop)
        } else {
            Text(who.name.take(1).uppercase(), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        }
    }
}

/** An emoji, or a custom one's picture. */
@Composable
private fun Mood(face: String, image: String) {
    if (image.isNotEmpty() && Skin.strangerMedia) AsyncImage(image, face, Modifier.size(18.dp), contentScale = ContentScale.Fit)
    else Text(face, style = MaterialTheme.typography.labelLarge, maxLines = 1)
}

/** Everything people did with one note of yours in a day. `everyone`: the whole list, when it's opened up. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NoticeCardView(row: NoteRow, card: NoticeCard, everyone: suspend () -> List<Doer>) {
    val session = LocalSession.current
    var shown by rememberSaveable(row.key) { mutableStateOf(false) }
    var open by rememberSaveable(row.key) { mutableStateOf(false) }
    if (row.hidden.isNotEmpty() && !shown) {
        Text(
            "${row.hidden}. Tap to show.",
            Modifier.fillMaxWidth().clickable { shown = true }.padding(14.dp),
            color = Skin.muted, style = MaterialTheme.typography.bodyMedium,
        )
        return
    }
    val about = row.context
    Column(
        Modifier.fillMaxWidth()
            .clickable(enabled = about != null && about.pubkey.isNotEmpty()) { about?.let { session.open(Screen.Thread(it.id)) } }
            .padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f)) {
                card.people.forEachIndexed { i, who -> Face(who, 34.dp, Modifier.offset(x = (-8 * i).dp)) }
            }
            Text(age(row.postedAt), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
            if (card.count > 1u) {
                Box(
                    Modifier.size(44.dp).clip(CircleShape).clickable { open = !open }
                        .semantics { contentDescription = if (open) "Hide who" else "Show who" },
                    contentAlignment = Alignment.Center,
                ) { Text(if (open) "▾" else "▸", color = Skin.muted, style = MaterialTheme.typography.titleMedium) }
            }
        }
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(card.who) }
                append(" ${card.did}")
            },
            style = MaterialTheme.typography.bodyLarge,
        )
        if (card.faces.isNotEmpty() || card.sats > 0uL) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for (t in card.faces) Pill {
                    Mood(t.face, t.image)
                    if (t.count > 1u) Text("${t.count}", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
                }
                if (card.sats > 0uL) Pill(strong = true) { Text("⚡ ${"%,d".format(card.sats.toLong())} sats", style = MaterialTheme.typography.labelLarge) }
            }
        }
        // A zap with something written on it says it here; more are in the list.
        card.people.singleOrNull()?.words?.takeIf { it.isNotEmpty() && !open }?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
        about?.let { ContextNote(it) }
        if (open) {
            var all by remember(row.key) { mutableStateOf(card.people) }
            LaunchedEffect(row) { all = everyone() }
            for (who in all) Row(
                Modifier.fillMaxWidth().clickable { session.open(Screen.Profile(who.pubkey)) }.padding(vertical = 5.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Face(who, 28.dp)
                Column(Modifier.weight(1f)) {
                    Text(who.name, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (who.words.isNotEmpty()) Text(who.words, color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                }
                when {
                    who.zapped -> Text("⚡ ${"%,d".format(who.sats.toLong())}", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
                    who.reposted -> Icon(Glyph.repost, Skin.muted, 18.dp, modifier = Modifier.semantics { contentDescription = "reposted" })
                    else -> Mood(who.face, who.image)
                }
            }
            val more = card.count.toInt() - all.size
            if (more > 0 && all.size >= 300) Text("and $more more", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun Pill(strong: Boolean = false, content: @Composable () -> Unit) {
    Row(
        Modifier.border(1.dp, if (strong) Skin.accent else Skin.line, MaterialTheme.shapes.small).padding(horizontal = 9.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically,
    ) { content() }
}
