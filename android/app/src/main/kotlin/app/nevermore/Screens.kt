package app.nevermore

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Person

/** The deck, with whatever is open over it (threads, profiles, the composer). */
@Composable
fun Shell() {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    val onDeck = session.stack.isEmpty()
    BackHandler(session.drawer.isOpen) { scope.launch { session.drawer.close() } }
    ModalNavigationDrawer(
        drawerState = session.drawer,
        // Closed, it's pulled out from the first column (see DeckScreen),
        // so swiping between columns stays the pager's.
        gesturesEnabled = session.drawer.isOpen,
        drawerContent = { Menu() },
    ) {
        Box(Modifier.fillMaxSize()) {
            DeckScreen()
            if (onDeck) {
                FloatingActionButton(
                    onClick = { session.open(Screen.Write(null)) },
                    Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(20.dp),
                    containerColor = Skin.accent,
                    contentColor = Skin.bg,
                ) { Text("✎", style = MaterialTheme.typography.titleLarge) }
            }
            val top = session.stack.lastOrNull()
            if (top != null) {
                BackHandler { session.back() }
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    key(top) {
                        when (val screen = top.screen) {
                            is Screen.Thread -> Titled("Thread") { ColumnPage(top.open.of("thread", "thread:${screen.id}")) }
                            is Screen.Hashtag -> Titled("#${screen.tag}") { ColumnPage(top.open.of("hashtag", "hashtag:${screen.tag}")) }
                            is Screen.Profile -> ProfileScreen(top, screen.pubkey)
                            is Screen.Write -> WriteScreen(screen)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Titled(title: String, content: @Composable () -> Unit) {
    val session = LocalSession.current
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { session.back() }) { Text("‹", style = MaterialTheme.typography.headlineSmall, color = Skin.muted) }
            Text(title, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider()
        content()
    }
}

@Composable
private fun ProfileScreen(entry: Entry, pubkey: String) {
    val session = LocalSession.current
    var person by remember { mutableStateOf<Person?>(null) }
    var busy by remember { mutableStateOf(false) }
    var unfollowing by remember { mutableStateOf(false) }
    LaunchedEffect(pubkey) { person = runCatching { session.core.person(pubkey) }.getOrNull() }
    Titled(person?.name ?: "Profile") {
        ColumnPage(entry.open.of("profile", "profile:$pubkey")) {
            val who = person ?: return@ColumnPage
            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    Box(
                        Modifier.size(72.dp).clip(CircleShape).background(Skin.raised).border(1.dp, Skin.line, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) {
                        // A stranger's picture isn't fetched until you follow them.
                        if (who.picture.isNotEmpty() && (who.following || who.me)) {
                            AsyncImage(who.picture, null, Modifier.size(72.dp), contentScale = ContentScale.Crop)
                        } else {
                            Text(who.name.take(1).uppercase(), style = MaterialTheme.typography.headlineSmall, color = Skin.muted)
                        }
                    }
                    Column(Modifier.weight(1f)) {
                        Text(who.name, style = MaterialTheme.typography.titleLarge)
                        if (who.nip05.isNotEmpty()) Text(who.nip05, color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                    }
                    if (!who.me) {
                        val follow: () -> Unit = {
                            busy = true
                            session.scope.launch {
                                runCatching { session.core.setFollowing(pubkey, !who.following) }
                                person = runCatching { session.core.person(pubkey) }.getOrNull() ?: person
                                busy = false
                            }
                        }
                        if (who.following) {
                            // Unfollowing asks first: it's one slip of the thumb away.
                            OutlinedButton(onClick = { unfollowing = true }, enabled = !busy) { Text("Following") }
                            if (unfollowing) {
                                AlertDialog(
                                    onDismissRequest = { unfollowing = false },
                                    title = { Text("Unfollow ${who.name}?") },
                                    confirmButton = {
                                        TextButton(onClick = { unfollowing = false; follow() }) { Text("Unfollow") }
                                    },
                                    dismissButton = { TextButton(onClick = { unfollowing = false }) { Text("Cancel") } },
                                )
                            }
                        } else {
                            Button(onClick = follow, enabled = !busy) { Text("Follow") }
                        }
                    }
                }
                if (who.about.isNotEmpty()) Text(who.about, style = MaterialTheme.typography.bodyMedium)
            }
            HorizontalDivider()
        }
    }
}

@Composable
private fun WriteScreen(screen: Screen.Write) {
    val session = LocalSession.current
    var text by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { session.back() }, enabled = !busy) { Text("Cancel", color = Skin.muted) }
            Box(Modifier.weight(1f))
            Button(
                enabled = !busy && text.isNotBlank(),
                onClick = {
                    busy = true
                    error = ""
                    session.scope.launch {
                        try {
                            val to = screen.to
                            if (to == null) session.core.post(text) else session.core.reply(to.id, text)
                            session.back()
                        } catch (e: Exception) {
                            error = e.said("Couldn't post")
                            busy = false
                        }
                    }
                },
            ) { Text(if (busy) "Sending…" else if (screen.to == null) "Post" else "Reply") }
        }
        HorizontalDivider()
        screen.to?.let { to ->
            Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                Text("Replying to ${to.author}", color = Skin.muted, fontStyle = FontStyle.Italic, style = MaterialTheme.typography.labelMedium)
                Text(to.text, color = Skin.muted, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
            }
            HorizontalDivider()
        }
        if (error.isNotEmpty()) Text(error, Modifier.padding(16.dp), color = MaterialTheme.colorScheme.error)
        OutlinedTextField(
            text, { text = it },
            Modifier.fillMaxWidth().weight(1f).padding(12.dp).focusRequester(focus),
            placeholder = { Text(if (screen.to == null) "What's on your mind?" else "Your reply") },
            enabled = !busy,
            textStyle = MaterialTheme.typography.bodyLarge,
        )
    }
}
