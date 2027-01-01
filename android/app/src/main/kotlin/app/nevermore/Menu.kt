package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Person

/**
 * The slide-out menu: who you are, your decks, and signing out. Pulled out
 * from the first column, or opened from the button at the top.
 */
@Composable
fun Menu() {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    var me by remember { mutableStateOf<Person?>(null) }
    var leaving by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { me = runCatching { session.core.person(session.account) }.getOrNull() }
    val close = { scope.launch { session.drawer.close() } }

    ModalDrawerSheet(drawerContainerColor = Skin.bg, drawerContentColor = Skin.text) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Row(
                Modifier.fillMaxWidth().clickable { close(); session.open(Screen.Profile(session.account)) }.padding(20.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Box(Modifier.size(52.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
                    val picture = me?.picture ?: ""
                    if (picture.isNotEmpty()) {
                        AsyncImage(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    } else {
                        Text((me?.name ?: "?").take(1).uppercase(), color = Skin.muted)
                    }
                }
                Column {
                    Text(me?.name ?: "You", style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val under = me?.nip05?.takeIf { it.isNotEmpty() } ?: me?.npub ?: ""
                    if (under.isNotEmpty()) Text(under, color = Skin.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                }
            }
            HorizontalDivider(color = Skin.line)

            // Folded to the deck you're on; tap to see the rest.
            var unfolded by remember { mutableStateOf(false) }
            LaunchedEffect(session.drawer.isOpen) { if (!session.drawer.isOpen) unfolded = false }
            val current = session.decks?.decks?.getOrNull(session.active)
            Row(
                Modifier.fillMaxWidth().clickable { unfolded = !unfolded }.padding(horizontal = 20.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text("Decks", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
                    if (!unfolded) Row(verticalAlignment = Alignment.CenterVertically) {
                        if (current?.hasIcon == true) DeckMark(current.face, Skin.text, 20.dp, Modifier.padding(end = 10.dp))
                        Text(current?.name ?: "", style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                Text(if (unfolded) "▾" else "▸", color = Skin.muted, style = MaterialTheme.typography.titleMedium)
            }
            if (unfolded) session.decks?.decks?.forEachIndexed { i, deck ->
                val on = i == session.active
                Row(
                    Modifier.fillMaxWidth()
                        .background(if (on) Skin.raised else Color.Transparent)
                        .clickable { session.active = i; close() }
                        .padding(horizontal = 20.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DeckMark(deck.face, if (on) Skin.text else Skin.muted, 22.dp, Modifier.padding(end = 12.dp).width(26.dp))
                    Text(deck.name, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = if (on) Skin.text else Skin.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("${deck.columns.size}", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                }
            }

            if (unfolded) Text(
                "Edit decks and columns",
                Modifier.fillMaxWidth().clickable { close(); session.open(Screen.EditDecks) }.padding(horizontal = 20.dp, vertical = 12.dp),
                color = Skin.link, style = MaterialTheme.typography.labelLarge,
            )
            HorizontalDivider(Modifier.padding(top = 10.dp), color = Skin.line)
            var unread by remember { mutableStateOf(0u) }
            LaunchedEffect(session.drawer.targetValue) {
                if (session.drawer.targetValue != androidx.compose.material3.DrawerValue.Open) return@LaunchedEffect
                // What's here already, at once; then what the relays have.
                runCatching { unread = session.core.unreadNotices(); unread = session.core.checkUnreadNotices() }
            }
            for ((label, screen) in listOf(
                "Search" to Screen.Search,
                "Messages" to Screen.Messages,
                "Notifications" to Screen.Feed("Notifications", "notifications"),
                "Bookmarks" to Screen.Feed("Bookmarks", "bookmarks"),
                "Drafts" to Screen.Drafts,
            )) {
                Row(
                    Modifier.fillMaxWidth().clickable { close(); session.open(screen) }.padding(horizontal = 20.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(label, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                    if (label == "Notifications" && unread > 0u) Text(
                        if (unread > 99u) "99+" else "$unread",
                        Modifier.clip(CircleShape).background(Skin.accent).padding(horizontal = 9.dp, vertical = 2.dp),
                        color = Skin.onAccent, style = MaterialTheme.typography.labelMedium,
                    )
                }
            }

            Spacer(Modifier.weight(1f))
            HorizontalDivider(color = Skin.line)
            Text(
                "Settings",
                Modifier.fillMaxWidth().clickable { close(); session.open(Screen.Settings()) }.padding(horizontal = 20.dp, vertical = 14.dp),
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                "Sign out",
                Modifier.fillMaxWidth().clickable { leaving = true }.padding(20.dp),
                color = Skin.danger,
                style = MaterialTheme.typography.titleMedium,
            )
        }
    }

    if (leaving) SignOutDialog { leaving = false }
}

/** Asks before signing out, and says what goes with it. */
@Composable
fun SignOutDialog(close: () -> Unit) {
    val session = LocalSession.current
    AlertDialog(
        onDismissRequest = close,
        title = { Text("Sign out?") },
        text = {
            Text(
                "Your decks stay synced to your account. You'll need your signer to sign in again, " +
                    "and this account's wallet connection is forgotten: you'd connect the wallet again too.",
            )
        },
        confirmButton = { TextButton(onClick = { close(); session.signOut() }) { Text("Sign out", color = Skin.danger) } },
        dismissButton = { TextButton(onClick = close) { Text("Stay") } },
    )
}
