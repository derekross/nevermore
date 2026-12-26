package app.nevermore

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.Deck
import uniffi.nm_mobile.DeckFace
import uniffi.nm_mobile.DeckIcon
import uniffi.nm_mobile.EmojiGroup
import uniffi.nm_mobile.deckIcons
import uniffi.nm_mobile.emojiGroups

/** Whether a deck has more than its initials to show. */
val Deck.hasIcon get() = face !is DeckFace.Initials

/** What stands for a deck, beside its name (so a screen reader skips it). */
@Composable
fun DeckMark(face: DeckFace, tint: Color, size: Dp = 22.dp, modifier: Modifier = Modifier) {
    val text = with(LocalDensity.current) { size.toSp() }
    Box(modifier.clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        when (face) {
            is DeckFace.Line -> Icon(face.path, tint, size)
            is DeckFace.Emoji -> Text(face.emoji, fontSize = text * 0.85f, maxLines = 1)
            is DeckFace.Initials -> Text(face.letters, color = tint, fontSize = text * 0.65f, maxLines = 1)
        }
    }
}

/**
 * Choose what stands for a deck: a line icon, an emoji, its initials, or
 * what it gets on its own. `picked` gets what `DeckEdit.SetDeckIcon` takes.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeckIconSheet(deck: Deck, close: () -> Unit, picked: (String) -> Unit) {
    var emoji by remember { mutableStateOf(deck.icon.startsWith("emoji:")) }
    var typed by remember { mutableStateOf("") }
    val icons by produceState(emptyList<DeckIcon>(), typed) { value = withContext(Dispatchers.Default) { deckIcons(typed) } }
    val groups by produceState(emptyList<EmojiGroup>(), typed) { value = withContext(Dispatchers.Default) { drawable(emojiGroups(typed)) } }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Skin.bg, contentColor = Skin.text) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Icon for ${deck.name}", style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice("Automatic", deck.icon.isEmpty()) { picked("") }
                Choice("Initials", deck.icon == "initials") { picked("initials") }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice("Icons", !emoji) { emoji = false }
                Choice("Emoji", emoji) { emoji = true }
            }
            OutlinedTextField(typed, { typed = it }, Modifier.fillMaxWidth(), label = { Text(if (emoji) "Search emoji" else "Search icons") }, singleLine = true)
            LazyVerticalGrid(GridCells.Adaptive(48.dp), Modifier.fillMaxWidth().height(360.dp)) {
                if (emoji) {
                    for (g in groups) {
                        item(span = { GridItemSpan(maxLineSpan) }) { Text(g.title, Modifier.padding(top = 8.dp), color = Skin.muted, style = MaterialTheme.typography.labelLarge) }
                        items(g.emoji, key = { it.emoji }) { e ->
                            Cell(e.name, deck.icon == "emoji:${e.emoji}", { picked("emoji:${e.emoji}") }) {
                                Text(e.emoji, Modifier.clearAndSetSemantics {}, style = MaterialTheme.typography.headlineSmall)
                            }
                        }
                    }
                    if (groups.isEmpty() && typed.isNotBlank()) nothing("No emoji match “$typed”")
                } else {
                    items(icons, key = { it.icon }) { i ->
                        val on = deck.icon == i.icon
                        Cell(i.label, on, { picked(i.icon) }) { Icon(i.path, if (on) Skin.accent else Skin.text, 24.dp) }
                    }
                    if (icons.isEmpty() && typed.isNotBlank()) nothing("No icons match “$typed”")
                }
            }
        }
    }
}

/** Without the emoji this phone's font is too old to draw. */
private fun drawable(groups: List<EmojiGroup>): List<EmojiGroup> {
    val paint = android.graphics.Paint()
    return groups.map { g -> g.copy(emoji = g.emoji.filter { paint.hasGlyph(it.emoji) }) }.filter { it.emoji.isNotEmpty() }
}

private fun androidx.compose.foundation.lazy.grid.LazyGridScope.nothing(text: String) =
    item(span = { GridItemSpan(maxLineSpan) }) { Text(text, Modifier.padding(vertical = 12.dp), color = Skin.muted) }

@Composable
private fun Cell(label: String, on: Boolean, pick: () -> Unit, content: @Composable () -> Unit) {
    Box(
        Modifier.height(48.dp).then(if (on) Modifier.border(1.dp, Skin.accent) else Modifier)
            .clickable(role = Role.Button, onClick = pick)
            .semantics { contentDescription = label; selected = on },
        contentAlignment = Alignment.Center,
    ) { content() }
}
