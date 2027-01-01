package app.nevermore

import androidx.compose.ui.draw.drawWithContent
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
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.runtime.collectAsState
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Mention
import uniffi.nm_mobile.Person

/** The deck, with whatever is open over it (threads, profiles, the composer). */
@Composable
fun Shell() {
    val session = LocalSession.current
    val scope = rememberCoroutineScope()
    val onDeck = session.stack.isEmpty()
    // The deck stays open under what covers it; a video in it shouldn't play on unseen.
    LaunchedEffect(onDeck) { if (!onDeck) hushVideo() }
    // A tapped notification opens its note, over whatever was showing.
    val asked by Engine.asked.collectAsState()
    LaunchedEffect(asked) {
        asked?.let {
            if (it.startsWith("dm:")) {
                val id = it.drop(3)
                val chat = if (id.isEmpty()) null else runCatching { session.core.conversations() }.getOrNull()?.find { c -> c.id == id }
                val top = session.stack.lastOrNull()?.screen
                when {
                    chat == null -> if (top !is Screen.Messages) session.open(Screen.Messages)
                    (top as? Screen.Chat)?.id != id -> session.open(Screen.Chat(id, title(chat)))
                }
            } else if ((session.stack.lastOrNull()?.screen as? Screen.Thread)?.id != it) session.open(Screen.Thread(it))
            scope.launch { session.drawer.close() }
            // Last: clearing it ends this effect.
            Engine.asked.value = null
        }
    }
    val askedLink by Engine.askedLink.collectAsState()
    val said = LocalContext.current
    LaunchedEffect(askedLink) {
        askedLink?.let {
            if (!session.openLink(it)) said.say("Nevermore can't open that kind of link yet")
            scope.launch { session.drawer.close() }
            Engine.askedLink.value = null
        }
    }
    BackHandler(session.drawer.isOpen) { scope.launch { session.drawer.close() } }
    ModalNavigationDrawer(
        drawerState = session.drawer,
        // Closed, it's pulled out from the first column (see DeckScreen),
        // so swiping between columns stays the pager's.
        gesturesEnabled = session.drawer.isOpen,
        drawerContent = { Menu() },
    ) {
        Box(Modifier.fillMaxSize()) {
            // Kept (its place in each column, its open feeds) but not drawn
            // while a screen covers it.
            Box(Modifier.fillMaxSize().drawWithContent { if (onDeck) drawContent() }) { DeckScreen() }
            if (onDeck) {
                FloatingActionButton(
                    onClick = { session.open(Screen.Write(null)) },
                    Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(20.dp),
                    containerColor = Skin.accent,
                    contentColor = Skin.onAccent,
                ) { Icon(Icons.compose, Skin.onAccent, 24.dp, modifier = Modifier.semantics { contentDescription = "Write" }) }
            }
            val top = session.stack.lastOrNull()
            if (top != null) {
                BackHandler { session.back() }
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    key(top) {
                        when (val screen = top.screen) {
                            is Screen.Thread -> Titled("Thread") { ColumnPage(top.open.of("thread", "thread:${screen.id}"), showContext = false) }
                            is Screen.Hashtag -> Titled("#${screen.tag}") { ColumnPage(top.open.of("hashtag", "hashtag:${screen.tag}")) }
                            is Screen.Profile -> ProfileScreen(top, screen.pubkey)
                            is Screen.Write -> Composer(screen)
                            is Screen.Search -> SearchScreen(top)
                            is Screen.Messages -> MessagesScreen()
                            is Screen.EditDecks -> DeckEditor()
                            is Screen.NewRoom -> NewRoomScreen()
                            is Screen.Drafts -> Titled("Drafts") {
                                // It opens as what it is: a note, a reply, a quote or an article.
                                DraftList(
                                    "", Modifier.fillMaxSize(),
                                    article = { a -> session.back(); session.open(Screen.WriteArticle(draft = a)) },
                                ) { d ->
                                    session.back()
                                    session.open(Screen.Write(d.replyTo, d.quoting, d))
                                }
                            }
                            is Screen.EditProfile -> EditProfileScreen()
                            is Screen.WriteArticle -> ArticleWriter(screen.edit, screen.body, screen.draft)
                            is Screen.People -> PeopleScreen(screen.pubkey, screen.followers)
                            is Screen.Stream -> StreamScreen(screen.address)
                            is Screen.Article -> ArticleScreen(screen.at)
                            is Screen.Settings -> SettingsScreen(screen.page)
                            is Screen.Web -> WebScreen()
                            is Screen.Chat -> ChatScreen(screen.id, screen.name)
                            is Screen.Feed -> Titled(screen.title) { ColumnPage(top.open.of(screen.feed, screen.feed)) }
                        }
                    }
                }
            }
            // In a room, looking at something else: a way back, and out.
            Box(Modifier.align(Alignment.BottomCenter).navigationBarsPadding()) { RoomStrip() }
        }
    }
}

@Composable
private fun Titled(title: String, content: @Composable () -> Unit) {
    val session = LocalSession.current
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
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
    var zapping by remember { mutableStateOf(false) }
    val context = LocalContext.current
    var failed by remember { mutableStateOf(false) }
    var asked by remember { mutableStateOf(0) }
    LaunchedEffect(pubkey, asked) {
        failed = false
        person = runCatching { session.core.person(pubkey) }.onFailure { failed = true }.getOrNull() ?: person
    }
    // The usual tabs at once; the ones this person has content for when their relays answer.
    var tabs by remember { mutableStateOf(session.core.usualProfileTabs(pubkey)) }
    var tab by entry::tab
    LaunchedEffect(pubkey) { runCatching { session.core.profileTabs(pubkey) }.onSuccess { if (it.isNotEmpty()) tabs = it } }
    Titled(person?.name ?: "Profile") {
        val header: @Composable () -> Unit = header@{
            if (person == null && failed) {
                Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("This profile didn't load.", color = Skin.muted)
                    OutlinedButton(onClick = { asked++ }) { Text("Try again") }
                }
            }
            val who = person ?: return@header
            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    Box(
                        Modifier.size(72.dp).clip(CircleShape).background(Skin.raised).border(1.dp, Skin.line, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) {
                        // A stranger's picture isn't fetched until you follow them, unless you load from everyone.
                        if (who.picture.isNotEmpty() && (who.following || who.media || who.me || Skin.strangerMedia)) {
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
                                    .onFailure { context.say(it.said(if (who.following) "Couldn't unfollow" else "Couldn't follow")) }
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
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (!who.me) {
                        IconButton(Icons.messages, "Message", Skin.text) {
                            runCatching { session.core.conversationWith(pubkey) }.onSuccess { session.open(Screen.Chat(it, who.name)) }
                        }
                        IconButton(Glyph.zap, "Zap", Skin.text) { zapping = true }
                    }
                    IconButton(Icons.share, "Copy npub", Skin.text) { context.copy(who.npub, if (who.me) "Copied your npub" else "Copied their npub") }
                    if (who.me) OutlinedButton(onClick = { session.open(Screen.EditProfile) }) { Text("Edit profile") }

                }
                if (zapping) ZapDialog(pubkey, who.name, null, { zapping = false })
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp)) {
                for (t in tabs) Column(Modifier.clickable { tab = t.key }.padding(horizontal = 10.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(t.label, color = if (t.key == tab) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge)
                    Box(Modifier.padding(top = 4.dp).width(24.dp).height(2.dp).background(if (t.key == tab) Skin.accent else Color.Transparent))
                }
            }
            HorizontalDivider()
        }
        val current = tabs.firstOrNull { it.key == tab } ?: tabs.firstOrNull()
        when {
            current == null -> header()
            current.key == "media" -> PictureGrid(entry.open.of("tab:media", current.feed), header)
            current.feed.isNotEmpty() -> key(current.key) { ColumnPage(entry.open.of("tab:${current.key}", current.feed), header) }
            current.key == "about" -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) { header(); AboutTab(pubkey) }
            else -> PeopleList(pubkey, current.key == "followers", header)
        }
    }
}

/** Search: people whose names match, then notes and articles. "#tag" opens the hashtag. */
@Composable
private fun SearchScreen(entry: Entry) {
    val session = LocalSession.current
    var typed by remember { mutableStateOf("") }
    var asked by remember { mutableStateOf("") }
    var people by remember { mutableStateOf<List<Mention>>(emptyList()) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    LaunchedEffect(asked) {
        people = if (asked.isEmpty()) emptyList() else runCatching { session.core.mentionCandidates(asked) }.getOrDefault(emptyList())
    }
    val keyboard = LocalSoftwareKeyboardController.current
    val go = {
        val q = typed.trim()
        keyboard?.hide()
        if (q.startsWith("#") && q.length > 1 && !q.contains(' ')) session.open(Screen.Hashtag(q.drop(1))) else asked = q
    }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            OutlinedTextField(
                typed, { typed = it.take(120) },
                Modifier.weight(1f).padding(vertical = 6.dp).focusRequester(focus),
                placeholder = { Text("Search people, notes, #tags") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { go() }),
            )
        }
        HorizontalDivider()
        if (asked.isNotEmpty()) {
            key(asked) {
                ColumnPage(entry.open.of("search:$asked", "search:$asked"), header = {
                    Column {
                        for (p in people) {
                            Row(
                                Modifier.fillMaxWidth().clickable { session.open(Screen.Profile(p.pubkey)) }.padding(horizontal = 16.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                Box(Modifier.size(40.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
                                    if (p.picture.isNotEmpty() && (p.follow || Skin.strangerMedia)) AsyncImage(p.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                    else Text(p.name.take(1).uppercase(), color = Skin.muted)
                                }
                                Column {
                                    Text(p.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    val under = if (p.follow) "following" else p.nip05
                                    if (under.isNotEmpty()) Text(under, color = Skin.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            }
                        }
                        if (people.isNotEmpty()) HorizontalDivider()
                    }
                })
            }
        }
    }
}
