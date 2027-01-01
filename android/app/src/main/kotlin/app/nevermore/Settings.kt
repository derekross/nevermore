package app.nevermore

import androidx.compose.material3.OutlinedButton
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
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
import androidx.compose.foundation.layout.imePadding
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.launch
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.sp
import android.content.Intent
import android.net.Uri
import android.os.Build
import coil3.SingletonImageLoader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.nm_mobile.Account
import uniffi.nm_mobile.MediaServers
import uniffi.nm_mobile.Muted
import uniffi.nm_mobile.TabPref

@Composable
internal fun Page(title: String, content: @Composable () -> Unit) {
    val session = LocalSession.current
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text(title, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) { content() }
    }
}

/** A section's title, as on the desktop. */
@Composable
internal fun Heading(text: String) = Text(text, Modifier.padding(top = 14.dp), color = Skin.text, style = MaterialTheme.typography.titleMedium)

/** A smaller title inside a section. */
@Composable
internal fun Sub(text: String) = Text(text, Modifier.padding(top = 6.dp), color = Skin.text, style = MaterialTheme.typography.labelLarge)

@Composable
internal fun Hint(text: String) = Text(text, color = Skin.muted, style = MaterialTheme.typography.bodySmall)

@Composable
internal fun Choice(label: String, on: Boolean, pick: () -> Unit) = Text(
    label,
    Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(onClick = pick).padding(horizontal = 14.dp, vertical = 9.dp),
    color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
)

@Composable
internal fun Toggle(label: String, hint: String, on: Boolean, enabled: Boolean = true, set: (Boolean) -> Unit) {
    // One control: the label names the switch for a screen reader, and
    // tapping anywhere on the row flips it.
    Row(
        Modifier.toggleable(on, enabled = enabled, role = Role.Switch, onValueChange = set),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodyLarge)
            if (hint.isNotEmpty()) Hint(hint)
        }
        Switch(on, null, enabled = enabled)
    }
}

/** A number with − and + beside it. */
@Composable
internal fun Stepper(value: Int, range: IntRange, label: String, set: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        TextButton(enabled = value > range.first, onClick = { set(value - 1) }) { Text("−", fontSize = 20.sp) }
        Text("$value", style = MaterialTheme.typography.titleMedium)
        TextButton(enabled = value < range.last, onClick = { set(value + 1) }) { Text("+", fontSize = 20.sp) }
        if (label.isNotEmpty()) Text(label, color = Skin.muted, style = MaterialTheme.typography.bodySmall)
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

@Composable
internal fun Entry(text: String, action: String = "Remove", danger: Boolean = true, remove: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        TextButton(onClick = remove) { Text(action, color = if (danger) Skin.danger else Skin.link) }
    }
}

@Composable
internal fun AddBox(placeholder: String, add: (String) -> Unit) {
    var typed by remember { mutableStateOf("") }
    Row(verticalAlignment = Alignment.CenterVertically) {
        // Trimmed when it's added: trimming at every key made a phrase with a space impossible to type.
        OutlinedTextField(typed, { typed = it }, Modifier.weight(1f), placeholder = { Text(placeholder) }, singleLine = true)
        TextButton(enabled = typed.isNotBlank(), onClick = { add(typed.trim()); typed = "" }, modifier = Modifier.semantics { contentDescription = "Add $placeholder" }) { Text("Add") }
    }
}

/**
 * Settings, in the desktop's sections with the desktop's names. How it looks
 * and what plays stay on this phone; the rest is your account's and syncs.
 * (Lenore and spell check aren't here: the assistant is on the desktop app,
 * and the phone's keyboard checks spelling.)
 */
@Composable
fun SettingsScreen(page: String) {
    when (page) {
        "appearance", "look" -> AppearancePage()
        "account", "accounts" -> AccountPage()
        "posting" -> PostingPage()
        "notify", "notifications" -> NotificationsPage()
        "media" -> MediaPage()
        "relays" -> RelaysPage()
        "wallet" -> WalletPage()
        "trust" -> WebOfTrustPage()
        "safety" -> SafetyPage()
        "muted" -> MutedPage()
        "compromised" -> CompromisedPage()
        "about" -> AboutPage()
        // The front page: every section, one tap away.
        else -> Page("Settings") {
            Go("Appearance", "Skin, interface size, accent colour and profile tabs.", "appearance")
            Go("Account & sync", "Your accounts, and syncing decks and settings between devices.", "account")
            Go("Posting", "Client tag, proof of work and reactions.", "posting")
            Go("Notifications", "Who and what you hear about.", "notifications")
            Go("Media", "What plays and loads by itself, the picture cache and media servers.", "media")
            Go("Relays", "Your relay lists, relay sign-in and the proxy.", "relays")
            Go("Wallet", "The wallet that pays your zaps, and its limits.", "wallet")
            Go("Web of trust", "TrustR and other services that rank people for you.", "trust")
            Go("Safety & spam", "Spam filter, mutes and what was signed.", "safety")
            Go("Compromised key", "Move to a new key, or help a friend who did.", "compromised")
            Go("About", "Nevermore ${BuildConfig.VERSION_NAME}", "about")
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AppearancePage() {
    val session = LocalSession.current
    val context = LocalContext.current
    Page("Appearance") {
        Heading("Appearance")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((key, label) in Skin.names) Choice(label, Skin.name == key) { Skin.pick(context, key) }
        }
        Hint(if (Skin.name == "system") "System follows your phone: its wallpaper colours, and light or dark." else "Each device keeps its own skin; this doesn't change the desktop.")
        Sub("Interface size")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((factor, label) in Skin.sizes) Choice(label, Skin.scale == factor) { Skin.size(context, factor) }
        }
        Hint("Makes text larger or smaller. Each device keeps its own size.")
        Sub("Accent colour")
        if (Skin.name == "system") Hint("The System skin uses your phone's own colours.") else {
            Hint("For the ${Skin.names.first { it.first == Skin.name }.second} skin. Each skin keeps its own.")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((name, colour) in Skin.accentChoices) {
                    val on = Skin.accentChoice == colour
                    Row(
                        Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable { Skin.accent(context, colour) }.padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (colour != null) Box(Modifier.size(14.dp).clip(CircleShape).background(Color(colour)))
                        Text(name, color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge)
                    }
                }
            }
        }

        Heading("Profiles")
        Hint("Some tabs only show when the person has that content. About always shows.")
        var tabs by remember { mutableStateOf<List<TabPref>>(emptyList()) }
        LaunchedEffect(Unit) { tabs = runCatching { session.core.profileTabPrefs() }.getOrDefault(emptyList()) }
        val save: (List<TabPref>) -> Unit = { next ->
            tabs = next
            session.scope.launch { runCatching { session.core.setProfileTabPrefs(next.map { it.key }, next.filter { it.hidden }.map { it.key }) } }
        }
        for ((i, tab) in tabs.withIndex()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(tab.label, color = if (tab.hidden) Skin.muted else Skin.text, style = MaterialTheme.typography.bodyLarge)
                    if (tab.optional) Hint("Optional")
                }
                IconButton("M18 15l-6-6-6 6", "Move ${tab.label} up", enabled = i > 0) { save(tabs.toMutableList().apply { add(i - 1, removeAt(i)) }) }
                IconButton("M6 9l6 6 6-6", "Move ${tab.label} down", enabled = i < tabs.size - 1) { save(tabs.toMutableList().apply { add(i + 1, removeAt(i)) }) }
                Switch(!tab.hidden, { shown -> save(tabs.map { if (it.key == tab.key) it.copy(hidden = !shown) else it }) }, enabled = tab.key != "about")
            }
        }
    }
}

@Composable
private fun AccountPage() {
    val session = LocalSession.current
    var accounts by remember { mutableStateOf<List<Account>>(emptyList()) }
    LaunchedEffect(Unit) { accounts = runCatching { session.core.accounts() }.getOrDefault(emptyList()) }
    Page("Account & sync") {
        Heading("Sync")
        val prefs = session.prefs
        Toggle(
            "Sync decks and settings between my devices",
            "Saved on your relays, encrypted so only you can read it.",
            prefs?.syncSettings ?: true, enabled = prefs != null,
        ) { on -> session.setPrefs { it.copy(syncSettings = on) } }

        Heading("Accounts")
        var leaving by remember { mutableStateOf(false) }
        for (a in accounts) {
            Row(Modifier.fillMaxWidth().border(1.dp, if (a.active) Skin.accent else Skin.line).padding(start = 14.dp, top = 6.dp, bottom = 6.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(a.name.ifEmpty { "Unnamed" } + if (a.active) "  ·  active" else "", style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(a.npub.take(14) + "…" + a.npub.takeLast(6), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                }
                if (a.active) TextButton(onClick = { leaving = true }) { Text("Sign out", color = Skin.danger) }
                else TextButton(onClick = { session.switchTo(a.pubkey) }) { Text("Switch") }
            }
        }
        if (leaving) SignOutDialog { leaving = false }
        TextButton(onClick = { session.addAccount() }) { Text("Add another account") }
        Hint("Each account signs through its own signer connection, kept in this phone's keystore. Each keeps its own decks, messages and wallet.")
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PostingPage() {
    val session = LocalSession.current
    val context = LocalContext.current
    Page("Posting") {
        val prefs = session.prefs
        if (prefs == null) { Hint("Loading…"); return@Page }
        Heading("Posting")
        Toggle("Use Nevermore client ID tag", "Adds [\"client\", \"Nevermore\"] to public posts so others can see which app posted them. Never added to private messages.", prefs.clientTag) { on -> session.setPrefs { it.copy(clientTag = on) } }
        Toggle("Search relays for people to mention", "If nobody on this phone matches, your search relays see what you typed.", prefs.mentionRelaySearch) { on -> session.setPrefs { it.copy(mentionRelaySearch = on) } }
        var estimate by remember { mutableStateOf("") }
        val bits = prefs.powBits.toInt()
        LaunchedEffect(bits) { estimate = runCatching { session.core.powEstimate(bits.toUByte()) }.getOrDefault("") }
        Toggle("Proof of work on my notes", "", bits > 0) { on -> session.setPrefs { it.copy(powBits = if (on) 16u else 0u) } }
        if (bits > 0) Stepper(bits, 1..32, "bits" + if (estimate.isNotEmpty()) " · $estimate" else "") { n -> session.setPrefs { it.copy(powBits = n.toUByte()) } }
        Text("Show ⛏ on notes with at least", style = MaterialTheme.typography.bodyLarge)
        Stepper(prefs.powBadgeMin.toInt(), 1..40, "bits") { n -> session.setPrefs { it.copy(powBadgeMin = n.toUByte()) } }

        Heading("Reactions")
        var editing by remember { mutableStateOf(-1) }
        val mine = prefs.reactions
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (i in 0 until 6) {
                val r = mine.getOrNull(i)
                Box(
                    // An empty square past the first empty one waits its turn.
                    Modifier.size(52.dp).border(1.dp, if (i == 0) Skin.accent else Skin.line).clickable(enabled = i <= mine.size) { editing = i },
                    contentAlignment = Alignment.Center,
                ) { Text(r ?: if (i == mine.size) "+" else "", fontSize = if (r != null) 26.sp else 18.sp, color = if (r != null) Skin.text else Skin.muted) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Hint("The first (outlined) is the default.")
            TextButton(onClick = { session.setPrefs { it.copy(reactions = emptyList()) } }) { Text("Reset") }
        }
        Hint("Tap a square to change it or make it the default. Hold the reaction button to see all six.")
        if (editing >= 0) {
            var typed by remember(editing) { mutableStateOf(mine.getOrNull(editing) ?: "") }
            val put: (List<String>) -> Unit = { next -> editing = -1; session.setPrefs { it.copy(reactions = next) } }
            AlertDialog(
                onDismissRequest = { editing = -1 },
                title = { Text("Reaction") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(typed, { typed = it.trim() }, placeholder = { Text("An emoji") }, singleLine = true)
                        Hint("Use your keyboard's emoji key.")
                        if (editing < mine.size) Row {
                            if (editing > 0) TextButton(onClick = { put(listOf(mine[editing]) + mine.filterIndexed { i, _ -> i != editing }) }) { Text("Make default") }
                            if (mine.size > 1) TextButton(onClick = { put(mine.filterIndexed { i, _ -> i != editing }) }) { Text("Remove", color = Skin.danger) }
                        }
                    }
                },
                confirmButton = {
                    TextButton(enabled = typed.isNotEmpty(), onClick = {
                        put(if (editing < mine.size) mine.mapIndexed { i, r -> if (i == editing) typed else r } else mine + typed)
                    }) { Text("Save") }
                },
                dismissButton = { TextButton(onClick = { editing = -1 }) { Text("Cancel") } },
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun NotificationsPage() {
    val session = LocalSession.current
    val context = LocalContext.current
    Page("Notifications") {
        val prefs = session.prefs
        if (prefs == null) { Hint("Loading…"); return@Page }
        Heading("Who")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Choice("From everyone", !prefs.networkNotifications) { session.setPrefs { it.copy(networkNotifications = false) } }
            Choice("Only from my network", prefs.networkNotifications) { session.setPrefs { it.copy(networkNotifications = true) } }
        }
        Hint("Collapses notifications from people outside your network.")

        Heading("On this phone")
        val store = remember { context.getSharedPreferences("notify", android.content.Context.MODE_PRIVATE) }
        var notify by remember { mutableStateOf(store.getBoolean("on", true)) }
        Toggle("Notify me on this phone", "Checks about every 15 minutes.", notify) {
            notify = it
            store.edit().putBoolean("on", it).apply()
            if (it) NotifyWorker.schedule(context.applicationContext) else NotifyWorker.pause(context.applicationContext)
        }
        if (notify) {
            var instant by remember { mutableStateOf(store.getBoolean("instant", false)) }
            Toggle("Instant", "Stays connected and uses more battery.", instant) {
                instant = it
                store.edit().putBoolean("instant", it).apply()
                if (it) AlertService.startIfWanted(context.applicationContext) else AlertService.stop(context.applicationContext)
            }
            var saving by remember { mutableStateOf(false) }
            val power = remember { context.getSystemService(android.os.PowerManager::class.java) }
            WhileShown(Unit) { saving = !power.isIgnoringBatteryOptimizations(context.packageName) }
            if (instant && saving) {
                Hint("Late while the phone sleeps, unless Nevermore's battery use is unrestricted.")
                OutlinedButton(onClick = { context.openAppSettings() }) { Text("Open the phone's settings") }
            }
            for ((sort, name) in NotifyWorker.sorts) {
                var wanted by remember(sort) { mutableStateOf(NotifyWorker.wants(context, sort)) }
                Toggle(name, "", wanted) {
                    wanted = it
                    store.edit().putBoolean("sort:$sort", it).apply()
                }
            }
            Hint("Sounds are in Android's settings for Nevermore.")
        }
        if (notify && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            Hint("Android isn't letting Nevermore show notifications.")
            OutlinedButton(onClick = { context.openAppSettings() }) { Text("Open the phone's settings") }
        }
    }
}

private fun size(bytes: Long): String = when {
    bytes <= 0 -> "Empty"
    bytes < 1_000_000 -> "${bytes / 1000} KB"
    else -> "%.1f MB".format(bytes / 1_000_000.0)
}

@Composable
private fun MediaPage() {
    val session = LocalSession.current
    val context = LocalContext.current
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
    Page("Media") {
        Heading("Media")
        Toggle("Play GIFs automatically", "", Skin.autoplayGifs) { Skin.playGifs(context, it) }
        Toggle("Play videos from people I follow automatically", "", Skin.autoplayVideos) { Skin.playVideos(context, it) }
        Toggle("Start videos muted (changes when you unmute one)", "", Skin.videoMuted) { Skin.muteVideos(context, it) }
        Toggle("Load pictures and media from people I don't follow", "", Skin.strangerMedia) { Skin.loadStrangers(context, it) }
        session.prefs?.let { prefs ->
            Toggle("Load pictures and media from people in my network", "", prefs.mediaFromNetwork) { on -> session.setPrefs { it.copy(mediaFromNetwork = on) } }
        }
        Hint("Loading media shows your IP address to the server it's on. \"My network\" adds people your follows follow.")

        Heading("Picture cache")
        var stored by remember { mutableStateOf("…") }
        var cleared by remember { mutableIntStateOf(0) }
        LaunchedEffect(cleared) {
            stored = withContext(Dispatchers.IO) { size(SingletonImageLoader.get(context).diskCache?.size ?: 0) }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Stored on this phone: $stored", Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            TextButton(enabled = stored != "Empty" && stored != "…", onClick = {
                session.scope.launch {
                    withContext(Dispatchers.IO) {
                        SingletonImageLoader.get(context).apply { diskCache?.clear(); memoryCache?.clear() }
                    }
                    cleared++
                }
            }) { Text("Clear") }
        }
        Hint("Keeps pictures on this phone so they don't download again.")

        Heading("Media servers (Blossom)")
        Hint("Uploads go to the first server and are copied to the rest. Location is removed from photos, not videos. Your list is public.")
        val s = servers
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        if (s != null) {
            if (!s.yours) Hint("You haven't chosen servers yet; these defaults are used. Adding one publishes your own list.")
            for (url in s.servers) if (s.yours) Entry(url) { edit(url, false) } else Text(url, style = MaterialTheme.typography.bodyMedium)
            AddBox("https://…") { edit(it, true) }
        }
    }
}

@Composable
private fun AboutPage() {
    val context = LocalContext.current
    val build = "${BuildConfig.VERSION_CODE} (${BuildConfig.BUILD_TYPE})"
    val platform = "Android ${Build.VERSION.RELEASE} (${Build.MANUFACTURER} ${Build.MODEL})"
    val repo = "https://github.com/derekross/nevermore"
    Page("About") {
        Text("Nevermore", style = MaterialTheme.typography.headlineMedium)
        Hint("A Nostr client with columns and web of trust. Lenore, the assistant, is on the desktop app.")
        for ((name, value) in listOf(
            "Version" to BuildConfig.VERSION_NAME, "Build" to build, "Platform" to platform, "License" to "MIT",
            "Your data" to "In the app's private storage on this phone, encrypted.",
        )) Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            Text(name, Modifier.padding(end = 0.dp).fillMaxWidth(0.28f), color = Skin.muted, style = MaterialTheme.typography.bodyMedium)
            Text(value, style = MaterialTheme.typography.bodyMedium)
        }
        Row {
            TextButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(repo))) } }) { Text("Source on GitHub") }
            TextButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$repo/issues"))) } }) { Text("Report a problem") }
        }
        TextButton(onClick = { context.copy("Nevermore ${BuildConfig.VERSION_NAME} (build $build) on $platform", "Version info copied") }) { Text("Copy version info") }
        Heading("Links from other apps")
        Hint("nostr: links open in Nevermore by themselves. For njump.me and njump.to links, Android wants you to allow it: open the page below, choose \"Add link\" and tick both.")
        TextButton(onClick = {
            val here = Uri.parse("package:${context.packageName}")
            runCatching {
                context.startActivity(Intent(if (Build.VERSION.SDK_INT >= 31) android.provider.Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS else android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, here))
            }.onFailure { context.say("Open Android's settings › Apps › Nevermore › Open by default") }
        }) { Text("Open njump links here") }
        Hint("Built with Rust, Jetpack Compose and rust-nostr. Icons from Lucide (ISC). Version info contains nothing about your account, so it's safe to paste into a bug report.")
    }
}

@Composable
internal fun MutedPage() {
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

