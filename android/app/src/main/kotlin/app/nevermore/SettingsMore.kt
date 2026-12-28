package app.nevermore

import androidx.compose.material3.OutlinedButton
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.nm_mobile.FriendProvider
import uniffi.nm_mobile.OldAccount
import uniffi.nm_mobile.Proxy
import uniffi.nm_mobile.RelayLists
import uniffi.nm_mobile.RelayRow
import uniffi.nm_mobile.RelaySignIn
import uniffi.nm_mobile.Safety
import uniffi.nm_mobile.Trustr
import uniffi.nm_mobile.Wallet
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private val LISTS = listOf(
    "outbox" to "Public outbox (write)",
    "inbox" to "Public inbox (read)",
    "dm" to "DM inbox (kind 10050)",
    "search" to "Search (NIP-50, kind 10007)",
    "broadcast" to "Broadcast (every post also goes here)",
    "indexer" to "Indexers (profile and relay-list lookups)",
    "blocked" to "Blocked (never connected to; kind 10006)",
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun RelaysPage() {
    val session = LocalSession.current
    val context = LocalContext.current
    var lists by remember { mutableStateOf<RelayLists?>(null) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { lists = runCatching { session.core.relayLists() }.getOrNull() ?: lists }
    val edit: (String, String, Boolean) -> Unit = edit@{ list, url, add ->
        error = ""
        val host = url.substringAfter("://").substringBefore('/').substringBefore(':')
        if (add && url.startsWith("ws://", ignoreCase = true) && !host.endsWith(".onion") && !BuildConfig.DEBUG) {
            error = "$url is not encrypted (ws://): anyone on the network between you and it could read and change what's sent. Use its wss:// address."
            return@edit
        }
        session.scope.launch {
            runCatching { session.core.editRelayList(list, url, add) }.onFailure { error = it.said("That change didn't go through") }
            round++
        }
    }
    Page("Relays") {
        Heading("Relays")
        Hint("Outbox: where your posts go and others read them. Inbox: where others send replies and mentions. These are published as your NIP-65 list, so changing one asks your signer.")
        val all = lists
        if (all == null) Hint("Loading…")
        if (error.isNotEmpty()) Text("Couldn't change this list: $error", color = Skin.danger)
        if (all != null) for ((key, title) in LISTS) {
            val relays = when (key) {
                "outbox" -> all.outbox; "inbox" -> all.inbox; "dm" -> all.dm; "search" -> all.search
                "broadcast" -> all.broadcast; "indexer" -> all.indexer; else -> all.blocked
            }
            Sub(title)
            for (url in relays) Entry(url) { edit(key, url, false) }
            if (relays.isEmpty()) Hint("None yet.")
            AddBox("wss://…") { edit(key, it, true) }
        }

        // What's connected right now, with what each relay says about itself.
        var connected by remember { mutableStateOf<List<RelayRow>?>(null) }
        var asked by remember { mutableIntStateOf(0) }
        var open by remember { mutableStateOf("") }
        LaunchedEffect(asked) { connected = runCatching { session.core.connectedRelays(asked > 0) }.getOrNull() ?: connected }
        Sub("Connected relays")
        Hint("Everything Nevermore is connected to right now, including relays it reached to read people you follow (outbox).")
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { Hint("Tap a relay to see what it says about itself (NIP-11). Checked once a day.") }
            TextButton(onClick = { asked++ }) { Text("Check again") }
        }
        val rows = connected
        if (rows == null) Hint("Loading…")
        for (r in rows.orEmpty()) Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable { open = if (open == r.url) "" else r.url }.padding(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(r.name.ifEmpty { r.url }, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            val badges = listOfNotNull(
                r.status, if (r.role == "yours") null else r.role,
                "sign-in required".takeIf { r.authRequired }, "paid".takeIf { r.paymentRequired }, "restricted writes".takeIf { r.restrictedWrites },
            )
            Hint(badges.joinToString("  ·  "))
            if (open == r.url) {
                if (r.name.isNotEmpty()) Hint(r.url)
                if (r.description.isNotEmpty()) Text(r.description, style = MaterialTheme.typography.bodySmall)
                if (r.software.isNotEmpty()) Hint("Software: ${r.software}")
                if (r.contact.isNotEmpty()) Hint("Contact: ${r.contact}")
                if (r.error.isNotEmpty()) Hint("Couldn't read its details: ${r.error}")
                Row {
                    if (r.paymentsUrl.startsWith("https://")) TextButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(r.paymentsUrl))) } }) { Text("Membership") }
                    if (r.postingPolicy.startsWith("https://")) TextButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(r.postingPolicy))) } }) { Text("Posting policy") }
                }
            }
        }

        // NIP-42: which relays may learn who you are.
        var auth by remember { mutableStateOf<RelaySignIn?>(null) }
        var authRound by remember { mutableIntStateOf(0) }
        LaunchedEffect(authRound) { auth = runCatching { session.core.relaySignIn() }.getOrNull() ?: auth }
        Heading("Relay sign-in")
        Hint("Some relays ask who you are before they serve you or take your posts (often DM inboxes and paid relays). Signing in tells that relay your public key and that you're connected now; your signer signs a short proof for it.")
        val a = auth
        if (a != null) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((key, label) in listOf("allowed" to "Only relays I allow", "mine" to "Also my own relays", "any" to "Any relay that asks")) Choice(label, a.policy == key) {
                    session.scope.launch { runCatching { session.core.setRelaySignInPolicy(key) }; authRound++ }
                }
            }
            if (a.policy == "any") Hint("Any relay that asks learns your public key, including relays reached only to read someone else's posts.")
            if (a.requests.isEmpty() && a.allowed.isEmpty()) Hint("No relay has asked yet.")
            for (url in a.requests) Entry("$url asked you to sign in", "Allow", danger = false) {
                session.scope.launch { runCatching { session.core.allowRelaySignIn(url, true) }; authRound++ }
            }
            for (url in a.allowed) Entry("$url · allowed", "Stop") {
                session.scope.launch { runCatching { session.core.allowRelaySignIn(url, false) }; authRound++ }
            }
        }

        // Tor / SOCKS5.
        var proxy by remember { mutableStateOf<Proxy?>(null) }
        var proxyError by remember { mutableStateOf("") }
        var saved by remember { mutableStateOf(false) }
        LaunchedEffect(Unit) { proxy = runCatching { session.core.proxy() }.getOrNull() }
        Heading("Proxy (Tor)")
        Hint("Route connections through a SOCKS5 proxy, such as Tor (Orbot) at 127.0.0.1:9050. \"Everything\" covers relays, pictures, video, link previews, uploads, GIF search and wallet lookups, with names looked up by the proxy. Audio rooms can't use a SOCKS proxy and connect directly. Changes apply after you close and reopen Nevermore.")
        val p = proxy
        if (p != null) {
            var mode by remember(p.mode) { mutableStateOf(p.mode) }
            var address by remember(p.address) { mutableStateOf(p.address) }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((key, label) in listOf("off" to "Off", "all" to "Everything", "onion" to ".onion relays only")) Choice(label, mode == key) { mode = key; saved = false }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(address, { address = it.trim(); saved = false }, Modifier.weight(1f), placeholder = { Text("127.0.0.1:9050") }, singleLine = true)
                TextButton(onClick = {
                    proxyError = ""
                    session.scope.launch {
                        runCatching { session.core.setProxy(mode, address) }
                            .onSuccess { proxy = it; saved = true }
                            .onFailure { proxyError = it.said("That didn't save") }
                    }
                }) { Text("Save") }
            }
            if (proxyError.isNotEmpty()) Text(proxyError, color = Skin.danger, style = MaterialTheme.typography.bodySmall)
            val now = when (p.running) {
                "all" -> "everything through ${p.runningAddress}"
                "onion" -> ".onion relays through ${p.runningAddress}"
                else -> "no proxy"
            }
            if (p.mode != p.running || (p.mode != "off" && p.address != p.runningAddress)) {
                val context = LocalContext.current
                Text(
                    "Saved, but not in use yet: connections still go by $now until Nevermore restarts.",
                    color = Skin.danger, style = MaterialTheme.typography.bodySmall,
                )
                OutlinedButton(onClick = {
                    // A fresh start of the whole app: the proxy is read once, when the core starts.
                    val again = context.packageManager.getLaunchIntentForPackage(context.packageName)
                        ?.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK or android.content.Intent.FLAG_ACTIVITY_CLEAR_TASK)
                    if (again != null) {
                        context.startActivity(again)
                        Runtime.getRuntime().exit(0)
                    }
                }) { Text("Restart now") }
            } else Hint("In use now: $now.")
        }
    }
}

@Composable
internal fun WalletPage() {
    val session = LocalSession.current
    var wallet by remember { mutableStateOf<Wallet?>(null) }
    LaunchedEffect(Unit) { wallet = session.core.wallet() }
    Page("Wallet") {
        Heading("Wallet")
        val w = wallet
        when {
            w == null -> Hint("Checking your wallet…")
            !w.connected -> WalletConnect { wallet = it }
            else -> {
                Text("A wallet is connected" + (w.alias?.let { " ($it)" } ?: "") + ".", style = MaterialTheme.typography.bodyLarge)
                w.balanceSats?.let { Text("Balance: $it sats") }
                Text("Zapped today: ${w.spentToday} sats", color = Skin.muted)
                var leaving by remember { mutableStateOf(false) }
                TextButton(onClick = { leaving = true }) { Text("Disconnect wallet", color = Skin.danger) }
                if (leaving) {
                    androidx.compose.material3.AlertDialog(
                        onDismissRequest = { leaving = false },
                        title = { Text("Disconnect this wallet?") },
                        text = { Text("Nevermore forgets the connection: to zap again you'll paste a connection string from your wallet. Your wallet and its balance aren't touched.") },
                        confirmButton = {
                            TextButton(onClick = {
                                leaving = false
                                session.scope.launch {
                                    runCatching { session.core.disconnectWallet() }
                                    wallet = session.core.wallet()
                                }
                            }) { Text("Disconnect", color = Skin.danger) }
                        },
                        dismissButton = { TextButton(onClick = { leaving = false }) { Text("Keep it") } },
                    )
                }
            }
        }
        val prefs = session.prefs
        if (prefs != null) {
            Limit("Most per zap", prefs.zapMaxSats, 1uL) { n -> session.setPrefs { it.copy(zapMaxSats = n) } }
            Limit("Most per day", prefs.zapDailySats, 1uL) { n -> session.setPrefs { it.copy(zapDailySats = n) } }
            Limit("Ask before zapping more than", prefs.zapConfirmAbove, 0uL) { n -> session.setPrefs { it.copy(zapConfirmAbove = n) } }
            Hint("Zaps over the limits are refused before anything is signed. Zapping an account your network says was compromised always asks first.")
        }
    }
}

/** A limit in sats: saved when what's typed is a number. */
@Composable
private fun Limit(label: String, value: ULong, least: ULong, set: (ULong) -> Unit) {
    var typed by remember(value) { mutableStateOf(value.toString()) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        OutlinedTextField(
            typed,
            { text ->
                typed = text.filter { it.isDigit() }.take(9)
                typed.toULongOrNull()?.takeIf { it >= least && it != value }?.let(set)
            },
            Modifier.fillMaxWidth(0.42f), singleLine = true, suffix = { Text("sats") },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        )
    }
}

/** TrustR: ask it to rank people from your point of view, see how that goes, refresh it, turn it off. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TrustrSection() {
    val session = LocalSession.current
    var trustr by remember { mutableStateOf<Trustr?>(null) }
    var asking by remember { mutableStateOf(false) }
    // It takes minutes, and may start or finish while this page is open.
    LaunchedEffect(Unit) {
        while (true) {
            trustr = session.core.trustr()
            delay(if (trustr?.working == true) 1000 else 3000)
        }
    }
    val act: (suspend () -> Unit) -> Unit = { work ->
        session.scope.launch {
            // What went wrong is in the status.
            runCatching { work() }
            trustr = session.core.trustr()
        }
    }
    Sub("TrustR")
    Hint("Ranks people from your point of view, far past the people your follows know. Nevermore uses it for strangers; your own network still decides first.")
    val t = trustr ?: return
    if (t.on) {
        val day = SimpleDateFormat.getDateInstance().format(Date(t.at.toLong() * 1000))
        Hint("${String.format(Locale.getDefault(), "%,d", t.people.toLong())} people ranked on $day." + when {
            t.stale && t.auto -> " Automatic refreshes haven't worked lately."
            t.stale -> " That's over a week ago: refresh it to count what changed since."
            else -> ""
        })
    }
    if (t.working) Hint("${t.step}…  This can take several minutes; you can leave this page.")
    if (t.error.isNotEmpty()) Text(t.error, color = Skin.danger)
    FlowRow {
        TextButton(enabled = !t.working, onClick = { asking = true }) { Text(if (t.on) "Refresh now" else "Use TrustR") }
        if (t.waiting) TextButton(onClick = { act { session.core.checkTrustr() } }) { Text("Check again") }
        if (t.working || t.waiting) TextButton(onClick = { act { session.core.cancelTrustr() } }) { Text("Cancel") }
        if (t.on) TextButton(onClick = { act { session.core.stopTrustr() } }) { Text("Turn off", color = Skin.danger) }
    }
    if (t.on || t.auto) {
        val next = when {
            !t.auto -> ""
            t.next.toLong() * 1000 <= System.currentTimeMillis() -> " Next: due now."
            else -> " Next: ${SimpleDateFormat.getDateInstance().format(Date(t.next.toLong() * 1000))}."
        }
        Toggle(
            "Refresh automatically",
            "While Nevermore is open, or the next time you open it, it sends a new public request to your signer without asking here first. Your signer still decides: let it always allow kind 37572 from Nevermore and refreshes are silent. For this account on this device.$next",
            t.auto,
        ) { on -> act { session.core.setTrustrAuto(if (on) 7u else 0u) } }
        if (t.auto) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((days, label) in listOf(7u to "Every week", 14u to "Every 2 weeks", 30u to "Every month")) {
                Choice(label, t.everyDays == days) { act { session.core.setTrustrAuto(days) } }
            }
        }
    }
    if (asking) androidx.compose.material3.AlertDialog(
        onDismissRequest = { asking = false },
        title = { Text("Ask TrustR to rank people?") },
        text = { Text("You sign a public request, sent to TrustR's relays. TrustR reads public follows, mutes and reports, up to three steps from you. The ranking it publishes from your point of view is public too.") },
        confirmButton = { TextButton(onClick = { asking = false; act { session.core.askTrustr() } }) { Text("Sign") } },
        dismissButton = { TextButton(onClick = { asking = false }) { Text("Cancel") } },
    )
}

@Composable
internal fun SafetyPage() {
    val session = LocalSession.current
    var safety by remember { mutableStateOf<Safety?>(null) }
    var error by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { safety = runCatching { session.core.safety() }.getOrNull() ?: safety }
    val act: (suspend () -> Unit) -> Unit = { work ->
        error = ""
        session.scope.launch {
            runCatching { work() }.onFailure { error = it.said("That change didn't go through") }
            round++
        }
    }
    Page("Safety & spam") {
        val prefs = session.prefs
        Heading("Spam")
        if (prefs != null) {
            Toggle("Collapse likely spam replies from strangers", "", prefs.spamFilter) { on -> session.setPrefs { it.copy(spamFilter = on) } }
            if (prefs.spamFilter) Row(verticalAlignment = Alignment.CenterVertically) {
                Text("at", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
                Stepper(prefs.spamPercent.toInt(), 50..99, "% spam score") { n -> session.setPrefs { it.copy(spamPercent = n.toUByte()) } }
            }
            Hint("Uses the nspam model on this phone to score an author from their recent notes. Never applies to people you follow; \"Not spam\" exempts an author. Higher means fewer notes collapsed.")
            Toggle(
                "Let strangers' replies through with ${prefs.powBadgeMin.toInt().coerceAtLeast(1)}+ bits of proof of work",
                "Replies from outside your network are normally collapsed. Proof of work costs the sender computing time, so enough of it can stand in for trust. They're still checked for spam. The number of bits is your ⛏ badge setting (Posting & alerts).",
                prefs.powPassesTrust,
            ) { on -> session.setPrefs { it.copy(powPassesTrust = on) } }
        }
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        val s = safety
        if (s == null) { Hint("Loading…"); return@Page }

        TrustrSection()

        Sub("Other trust providers")
        Hint("Any service that publishes NIP-85 rank cards. Nevermore uses them for strangers TrustR hasn't ranked. Published as your kind 10040 list, which other apps read too.")
        if (s.providers.isEmpty()) Hint("None.")
        for (p in s.providers) {
            val label = p.name.ifEmpty { p.pubkey.take(16) + "…" } + if (p.note.isNotEmpty()) "  ${p.note}" else ""
            Entry(label) { act { session.core.setTrustProvider(p.pubkey, p.note, false) } }
        }
        var service by remember { mutableStateOf("") }
        var relay by remember { mutableStateOf("") }
        OutlinedTextField(service, { service = it.trim() }, Modifier.fillMaxWidth(), placeholder = { Text("Service key (npub)") }, singleLine = true)
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(relay, { relay = it.trim() }, Modifier.weight(1f), placeholder = { Text("wss://relay") }, singleLine = true)
            TextButton(enabled = service.isNotEmpty(), onClick = {
                val (k, r) = service to relay
                act { session.core.setTrustProvider(k, r, true) }
                service = ""; relay = ""
            }) { Text("Add") }
        }
        // Providers people you follow use: copy one (their view of trust).
        var friends by remember { mutableStateOf<List<FriendProvider>?>(null) }
        var looking by remember { mutableStateOf(false) }
        TextButton(enabled = !looking, onClick = {
            looking = true
            session.scope.launch {
                friends = runCatching { session.core.friendsTrustProviders() }.getOrDefault(emptyList())
                looking = false
            }
        }) { Text(if (looking) "Looking…" else "See what people you follow use") }
        friends?.let { found ->
            if (found.isEmpty()) Hint("Nobody you follow has a trust provider list yet.")
            for (f in found) Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(f.service.take(16) + "…" + if (f.relay.isNotEmpty()) "  ${f.relay}" else "", style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    val more = f.count.toInt() - f.users.size
                    Hint("Used by " + f.users.joinToString(", ") + if (more > 0) " and $more more" else "")
                }
                TextButton(onClick = { act { session.core.setTrustProvider(f.service, f.relay, true) } }) { Text("Use") }
            }
        }

        Sub("Not spam")
        Hint("People you marked \"Not spam\". Filters never collapse their posts. Kept with your settings.")
        if (s.notSpam.isEmpty()) Hint("Nobody yet.")
        for (p in s.notSpam) Entry(p.name) { act { session.core.setNotSpam(p.pubkey, false) } }

        Sub("Filtered this session")
        Hint("Authors whose posts were collapsed since Nevermore started, and why. Nothing is deleted: collapsed posts open with a tap.")
        if (s.filtered.isEmpty()) Hint("Nothing filtered yet.")
        for (p in s.filtered) Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).clickable { session.open(Screen.Profile(p.pubkey)) }) {
                Text(p.name, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Hint("${p.note} · ${p.count} " + if (p.count == 1u) "post" else "posts")
            }
            TextButton(onClick = { act { session.core.setNotSpam(p.pubkey, true) } }) { Text("Not spam") }
        }
        if (s.droppedRelays.isNotEmpty()) {
            Hint("Relays dropped for this session because most of what they sent was the same posts again and again. Your own relays are never dropped.")
            for (r in s.droppedRelays) Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(r.name, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                    Hint("${r.count} duplicate posts")
                }
                TextButton(onClick = { act { session.core.forgiveRelay(r.name) } }) { Text("Use again") }
            }
        }

        Sub("Muted")
        Column(Modifier.fillMaxWidth().clickable { session.open(Screen.Settings("muted")) }.padding(vertical = 6.dp)) {
            Text("Muted people, words, hashtags and threads  ›", style = MaterialTheme.typography.bodyLarge)
        }

        Heading("Signed by Nevermore")
        Hint("Everything Nevermore asked your signer to sign for this account, newest first. Changes to your profile, follows, mutes and relays are described so you can check nothing was signed that you didn't ask for.")
        if (s.signatures.isEmpty()) Hint("Nothing signed yet.")
        var shown by remember { mutableIntStateOf(20) }
        val time = remember { SimpleDateFormat("d MMM HH:mm", Locale.getDefault()) }
        for (e in s.signatures.take(shown)) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(time.format(Date(e.at.toLong() * 1000)), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
            Column(Modifier.weight(1f)) {
                Text(e.summary.ifEmpty { "Kind ${e.kind}" }, style = MaterialTheme.typography.bodySmall)
                if (e.outcome != "signed") Text(
                    when (e.outcome) { "cancelled" -> "Cancelled"; "declined" -> "Declined by signer"; else -> "Failed" },
                    color = Skin.danger, style = MaterialTheme.typography.labelSmall,
                )
            }
        }
        if (s.signatures.size > shown) TextButton(onClick = { shown += 40 }) { Text("Show more") }
    }
}

private const val CLAIM = "My old key was compromised. This is my new key. Anything my old key posts now isn't me. If you know me, please check with me another way before you trust or vouch for this."

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun CompromisedPage() {
    val session = LocalSession.current
    var typed by remember { mutableStateOf("") }
    var old by remember { mutableStateOf("") }
    var account by remember { mutableStateOf<OldAccount?>(null) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }
    var claim by remember { mutableStateOf(CLAIM) }
    var picked by remember { mutableStateOf(setOf<String>()) }
    // Run a step, then look again at what's known about the old key.
    val step: (String, suspend () -> String) -> Unit = { working, work ->
        if (!busy) {
            busy = true
            message = working
            session.scope.launch {
                val said = runCatching { work() }.getOrElse { it.said("That didn't go through") }
                if (old.isNotEmpty()) runCatching { session.core.oldAccount(old) }.onSuccess { account = it }.onFailure { if (account == null) message = it.said("Couldn't look that key up") }
                if (said.isNotEmpty() || account != null) message = said
                busy = false
            }
        }
    }
    // Names of the people to ask arrive in the background: look again.
    LaunchedEffect(old) {
        if (old.isEmpty()) return@LaunchedEffect
        for (wait in listOf(4, 8)) {
            delay(wait * 1000L)
            if (account?.friends?.any { it.name.startsWith("npub") } != true) break
            if (!busy) runCatching { session.core.oldAccount(old) }.onSuccess { account = it }
        }
    }
    Page("Compromised key") {
        Heading("My key was compromised")
        Hint("If your old key was compromised: sign in with your new key, then work through these steps. People who know you vouch for the new key, and their followers see a warning on your old profile pointing here.")
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(typed, { typed = it.trim() }, Modifier.weight(1f), placeholder = { Text("Your old (compromised) npub") }, singleLine = true)
            TextButton(enabled = typed.isNotEmpty() && !busy, onClick = { old = typed; account = null; picked = emptySet(); step("Looking up your old key…") { "" } }) { Text("Look up") }
        }
        if (message.isNotEmpty()) Text(message, style = MaterialTheme.typography.bodyMedium)
        val a = account
        if (a != null) {
            Sub(if (a.claimed) "1. Claim  ✓ posted" else "1. Say what happened")
            if (!a.claimed) {
                Hint("A normal note from your new key naming ${a.name.ifEmpty { "your old key" }}. Everyone can read it; it's what friends vouch for.")
                OutlinedTextField(claim, { claim = it }, Modifier.fillMaxWidth(), minLines = 3)
                TextButton(enabled = !busy, onClick = {
                    val text = claim
                    step("Posting your claim…") { session.core.claimMigration(old, text); "Claim posted. Now ask people who know you to vouch for it." }
                }) { Text("Post claim") }
            }

            Sub("2. Ask people who know you to vouch")
            Hint(if (a.friends.isEmpty()) "Nobody found who follows your old key back." else "People your old key followed who follow it back. They'll see the request in their notifications and can vouch after checking with you.")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for (f in a.friends) {
                    val on = f.asked || f.pubkey in picked
                    Text(
                        (if (f.asked) "✓ " else "") + f.name + if (f.verifies) "  · verifies key moves" else "",
                        Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(enabled = !f.asked) { picked = if (f.pubkey in picked) picked - f.pubkey else picked + f.pubkey }.padding(horizontal = 10.dp, vertical = 7.dp),
                        color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelMedium,
                    )
                }
            }
            TextButton(enabled = !busy && picked.isNotEmpty() && a.claimed, onClick = {
                val keys = picked.toList()
                picked = emptySet()
                step("Asking…") {
                    session.core.askToVouch(old, keys)
                    "Asked ${keys.size} ${if (keys.size == 1) "person" else "people"}. They'll see it in their notifications."
                }
            }) { Text(if (picked.isNotEmpty()) "Ask ${picked.size}" else "Ask") }

            Sub("3. Bring over your profile and follows")
            Hint("Copies only the profile fields your new key doesn't have yet. Follows are added in batches; nobody you already follow is removed.")
            Row {
                TextButton(enabled = !busy && a.profileToCopy, onClick = {
                    step("Copying your profile…") { session.core.copyOldProfile(old); "Profile filled in from your old one (fields you'd already set were kept)." }
                }) { Text("Copy profile") }
                TextButton(enabled = !busy && a.toFollow > 0u, onClick = {
                    step("Following…") {
                        val n = session.core.adoptFollows(old)
                        if (n == 0u) "You already follow everyone your old key followed." else "Now following $n more people from your old key."
                    }
                }) { Text(if (a.toFollow > 0u) "Follow ${a.toFollow} people" else "Follows up to date") }
            }
        }

        // Kind 11871: saying you check key moves for people you know.
        var verifies by remember { mutableStateOf<Boolean?>(null) }
        var note by remember { mutableStateOf("") }
        LaunchedEffect(Unit) { verifies = runCatching { session.core.verifiesMigrations() }.getOrNull() }
        Heading("Helping friends who lost their key")
        Hint("When someone you know moves to a new key, they ask people to vouch for it. Saying you check key migrations shows on your profile and marks you in their list of people to ask. Only vouch after checking with them another way: a call, in person, or something only they would know.")
        Toggle("I check key migrations for people I know", "", verifies == true, enabled = verifies != null) { on ->
            val before = verifies
            verifies = on
            note = if (on) "Publishing that you verify key migrations…" else "Taking that back…"
            session.scope.launch {
                runCatching { session.core.setVerifiesMigrations(on) }
                    .onSuccess { note = if (on) "Published: people can see you verify key migrations." else "Done: you no longer say you verify key migrations." }
                    .onFailure { verifies = before; note = it.said("That didn't go through") }
            }
        }
        if (note.isNotEmpty()) Hint(note)
    }
}
