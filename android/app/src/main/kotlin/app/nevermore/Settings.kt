package app.nevermore

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.foundation.border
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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.launch
import uniffi.nm_mobile.MediaServers
import uniffi.nm_mobile.Muted
import uniffi.nm_mobile.RelayLists
import uniffi.nm_mobile.Wallet

@Composable
private fun Page(title: String, content: @Composable () -> Unit) {
    val session = LocalSession.current
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text(title, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) { content() }
    }
}

@Composable
private fun Heading(text: String) = Text(text, Modifier.padding(top = 10.dp), color = Skin.muted, style = MaterialTheme.typography.labelLarge)

@Composable
private fun Hint(text: String) = Text(text, color = Skin.muted, style = MaterialTheme.typography.bodySmall)

@Composable
private fun Choice(label: String, on: Boolean, pick: () -> Unit) = Text(
    label,
    Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(onClick = pick).padding(horizontal = 14.dp, vertical = 9.dp),
    color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
)

@Composable
private fun Toggle(label: String, hint: String, on: Boolean, set: (Boolean) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodyLarge)
            if (hint.isNotEmpty()) Hint(hint)
        }
        Switch(on, set)
    }
}

@Composable
private fun Go(label: String, hint: String, page: String) {
    val session = LocalSession.current
    Column(Modifier.fillMaxWidth().clickable { session.open(Screen.Settings(page)) }.padding(vertical = 8.dp)) {
        Text("$label  ›", style = MaterialTheme.typography.bodyLarge)
        if (hint.isNotEmpty()) Hint(hint)
    }
}

/** Settings. How it looks stays on this phone; relays, mutes and the rest are your account's. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(page: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    when (page) {
        "relays" -> RelaysPage()
        "muted" -> MutedPage()
        "media" -> MediaPage()
        "wallet" -> WalletPage()
        "accounts" -> AccountsPage()
        "look" -> Page("Appearance") {
            Heading("Skin")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((key, label) in Skin.names) Choice(label, Skin.name == key) { Skin.pick(context, key) }
            }
            Hint(if (Skin.name == "system") "System follows your phone: its wallpaper colours, and light or dark." else "Each device keeps its own skin; this doesn't change the desktop.")
            Heading("Text size")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((factor, label) in Skin.sizes) Choice(label, Skin.scale == factor) { Skin.size(context, factor) }
            }
            Heading("Pictures")
            Toggle("Load pictures from people I don't follow", "Loading a picture tells its server you're here. Off, they load when you tap.", Skin.strangerMedia) { Skin.loadStrangers(context, it) }
        }
        "notify" -> Page("Notifications") {
            val prefs = remember { context.getSharedPreferences("notify", android.content.Context.MODE_PRIVATE) }
            var notify by remember { mutableStateOf(prefs.getBoolean("on", true)) }
            Toggle("Check for replies, mentions and zaps", "About every 15 minutes while the app is closed. Nothing stays connected in between.", notify) {
                notify = it
                prefs.edit().putBoolean("on", it).apply()
                if (it) NotifyWorker.schedule(context.applicationContext) else NotifyWorker.pause(context.applicationContext)
            }
            if (notify && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                Hint("Android isn't letting Nevermore show notifications. Allow them in the phone's settings for this app.")
            }
        }
        "about" -> Page("About") {
            Text("Nevermore ${BuildConfig.VERSION_NAME} for Android", style = MaterialTheme.typography.bodyLarge)
            Hint("Lenore, the assistant, and the summary column are on the desktop app only.")
        }
        // The front page: every section, one tap away.
        else -> Page("Settings") {
            Go("Appearance", "Skin, text size, and whose pictures load.", "look")
            Go("Notifications", "Checking for replies, mentions and zaps.", "notify")
            Go("Accounts", "Switch accounts, or add another.", "accounts")
            Go("Relays", "Where you post, where you're reached, and the rest.", "relays")
            Go("Media servers", "Where your photos and videos are uploaded.", "media")
            Go("Muted", "People, words, hashtags and threads you've muted.", "muted")
            Go("Wallet", "The wallet that pays your zaps.", "wallet")
            Go("About", "Nevermore ${BuildConfig.VERSION_NAME}", "about")
            Text("Sign out", Modifier.clickable { session.signOut() }.padding(vertical = 10.dp), color = Skin.danger, style = MaterialTheme.typography.titleMedium)
        }
    }
}

private val LISTS = listOf(
    Triple("outbox", "Where you post", "Your public notes go to these."),
    Triple("inbox", "Where you're reached", "Replies and mentions for you are looked for here."),
    Triple("dm", "Private messages", "Messages for you arrive here. Without any, nobody can message you."),
    Triple("search", "Search", "Asked when you search."),
    Triple("broadcast", "Broadcast", "Every post also goes to these."),
    Triple("indexer", "Lookups", "Asked for people's profiles and relay lists."),
    Triple("blocked", "Blocked", "Never connected to."),
)

@Composable
private fun RelaysPage() {
    val session = LocalSession.current
    var lists by remember { mutableStateOf<RelayLists?>(null) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { lists = runCatching { session.core.relayLists() }.getOrNull() ?: lists }
    val edit: (String, String, Boolean) -> Unit = { list, url, add ->
        error = ""
        session.scope.launch {
            runCatching { session.core.editRelayList(list, url, add) }.onFailure { error = it.said("That change didn't go through") }
            round++
        }
    }
    Page("Relays") {
        val all = lists
        if (all == null) Hint("Loading…")
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        if (all != null) for ((key, title, hint) in LISTS) {
            val relays = when (key) {
                "outbox" -> all.outbox; "inbox" -> all.inbox; "dm" -> all.dm; "search" -> all.search
                "broadcast" -> all.broadcast; "indexer" -> all.indexer; else -> all.blocked
            }
            Heading(title)
            Hint(hint)
            for (url in relays) Entry(url) { edit(key, url, false) }
            if (relays.isEmpty()) Hint("None.")
            AddBox("wss://…") { edit(key, it, true) }
        }
    }
}

@Composable
private fun Entry(text: String, remove: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        TextButton(onClick = remove) { Text("Remove", color = Skin.danger) }
    }
}

@Composable
private fun AddBox(placeholder: String, add: (String) -> Unit) {
    var typed by remember { mutableStateOf("") }
    Row(verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(typed, { typed = it.trim() }, Modifier.weight(1f), placeholder = { Text(placeholder) }, singleLine = true)
        TextButton(enabled = typed.isNotEmpty(), onClick = { add(typed); typed = "" }) { Text("Add") }
    }
}

@Composable
private fun MutedPage() {
    val session = LocalSession.current
    var muted by remember { mutableStateOf<Muted?>(null) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { muted = runCatching { session.core.muted() }.getOrNull() ?: muted }
    val set: (String, String, Boolean) -> Unit = { kind, value, on ->
        error = ""
        session.scope.launch {
            runCatching { session.core.setMuted(kind, value, on) }.onFailure { error = it.said("That change didn't go through") }
            round++
        }
    }
    Page("Muted") {
        val m = muted
        if (m == null) Hint("Loading…")
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        if (m != null) {
            Heading("People")
            for (p in m.people) Entry(p.name) { set("person", p.pubkey, false) }
            if (m.people.isEmpty()) Hint("Nobody. Mute someone from the menu on one of their notes.")
            Heading("Words")
            for (w in m.words) Entry(w) { set("word", w, false) }
            AddBox("A word or phrase") { set("word", it, true) }
            Heading("Hashtags")
            for (h in m.hashtags) Entry("#$h") { set("hashtag", h, false) }
            AddBox("#hashtag") { set("hashtag", it, true) }
            Heading("Threads")
            if (m.threads.isEmpty()) Hint("None.") else for (t in m.threads) Entry("Thread ${t.take(8)}…") { set("thread", t, false) }
        }
    }
}

@Composable
private fun MediaPage() {
    val session = LocalSession.current
    var servers by remember { mutableStateOf<MediaServers?>(null) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { servers = runCatching { session.core.mediaServers() }.getOrNull() ?: servers }
    val edit: (String, Boolean) -> Unit = { url, add ->
        error = ""
        session.scope.launch {
            runCatching { session.core.editMediaServer(url, add) }.onFailure { error = it.said("That change didn't go through") }
            round++
        }
    }
    Page("Media servers") {
        val s = servers
        Hint("Photos and videos go to the first server and are copied to the others. Photos lose their location and other metadata before they leave the phone.")
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        if (s != null) {
            if (!s.yours) Hint("You haven't chosen any yet: these are Nevermore's defaults.")
            for (url in s.servers) if (s.yours) Entry(url) { edit(url, false) } else Text(url, style = MaterialTheme.typography.bodyMedium)
            AddBox("https://…") { edit(it, true) }
        }
    }
}

@Composable
private fun WalletPage() {
    val session = LocalSession.current
    var wallet by remember { mutableStateOf<Wallet?>(null) }
    LaunchedEffect(Unit) { wallet = session.core.wallet() }
    Page("Wallet") {
        val w = wallet
        when {
            w == null -> Hint("Checking your wallet…")
            !w.connected -> WalletConnect { wallet = it }
            else -> {
                Text("A wallet is connected" + (w.alias?.let { " ($it)" } ?: "") + ".", style = MaterialTheme.typography.bodyLarge)
                w.balanceSats?.let { Text("Balance: $it sats") }
                Text("Zapped today: ${w.spentToday} sats", color = Skin.muted)
                TextButton(onClick = {
                    session.scope.launch {
                        runCatching { session.core.disconnectWallet() }
                        wallet = session.core.wallet()
                    }
                }) { Text("Disconnect wallet", color = Skin.danger) }
            }
        }
    }
}
