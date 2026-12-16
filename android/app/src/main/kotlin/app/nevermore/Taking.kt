package app.nevermore

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.nm_mobile.Account
import uniffi.nm_mobile.Answers
import uniffi.nm_mobile.Follower
import uniffi.nm_mobile.PollState
import uniffi.nm_mobile.ProfileFields

@Composable
private fun Top(title: String, action: @Composable () -> Unit = {}) {
    val session = LocalSession.current
    Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        TextButton(onClick = { session.back() }) { Text("‹", style = MaterialTheme.typography.headlineSmall, color = Skin.muted) }
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        action()
    }
    HorizontalDivider()
}

/** A poll's choices: tap to vote (again to change it); the counts show once you have, or it's over. */
@Composable
fun PollBox(id: String, options: List<JSONObject>, multi: Boolean) {
    val session = LocalSession.current
    val context = LocalContext.current
    var state by remember(id) { mutableStateOf<PollState?>(null) }
    var picked by remember(id) { mutableStateOf<Set<String>>(emptySet()) }
    var busy by remember(id) { mutableStateOf(false) }
    LaunchedEffect(id) { state = runCatching { session.core.poll(id) }.getOrNull() }
    val s = state
    val mine = s?.mine?.toSet() ?: emptySet()
    val shown = s != null && (s.ended || mine.isNotEmpty())
    val vote: (List<String>) -> Unit = { picks ->
        busy = true
        session.scope.launch {
            runCatching { session.core.vote(id, picks) }.onFailure { context.say(it.said("That vote didn't go through")) }
            state = runCatching { session.core.poll(id) }.getOrNull() ?: state
            picked = emptySet()
            busy = false
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (option in options) {
            val key = option.optString("id")
            val votes = s?.counts?.firstOrNull { it.option == key }?.votes?.toInt() ?: 0
            val total = s?.counts?.sumOf { it.votes.toInt() }?.coerceAtLeast(1) ?: 1
            val on = key in mine || key in picked
            Box(
                Modifier.fillMaxWidth().height(androidx.compose.foundation.layout.IntrinsicSize.Min)
                    .border(1.dp, if (on) Skin.accent else Skin.line)
                    .clickable(enabled = !busy && s?.ended != true) {
                        if (multi) picked = if (key in picked) picked - key else picked + key else vote(listOf(key))
                    },
            ) {
                if (shown) Box(Modifier.fillMaxWidth(votes.toFloat() / total).fillMaxHeight().background(Skin.raised))
                Row(Modifier.padding(10.dp)) {
                    Text(option.optString("label"), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                    if (shown) Text("$votes", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                }
            }
        }
        if (multi && picked.isNotEmpty()) TextButton(enabled = !busy, onClick = { vote(picked.toList()) }) { Text("Vote") }
        Text(
            when {
                s == null -> "Counting votes…"
                s.ended -> "Poll closed · ${s.voters} voted"
                mine.isNotEmpty() -> "${s.voters} voted · tap another to change your vote"
                multi -> "Pick any, then Vote · ${s.voters} voted"
                else -> "Tap to vote · ${s.voters} voted"
            },
            color = Skin.muted, style = MaterialTheme.typography.labelSmall,
        )
    }
}

/** Going, maybe or no to a calendar event. */
@Composable
fun AnswerBox(id: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    var answers by remember(id) { mutableStateOf<Answers?>(null) }
    var busy by remember(id) { mutableStateOf(false) }
    LaunchedEffect(id) { answers = runCatching { session.core.answers(id) }.getOrNull() }
    val a = answers
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((status, label, count) in listOf(
            Triple("accepted", "Going", a?.going), Triple("tentative", "Maybe", a?.maybe), Triple("declined", "Can't go", a?.declined),
        )) {
            val on = a?.mine == status
            Text(
                label + (count?.takeIf { it > 0u }?.let { " $it" } ?: ""),
                Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(enabled = !busy) {
                    busy = true
                    session.scope.launch {
                        runCatching { session.core.answer(id, status) }.onFailure { context.say(it.said("That answer didn't go through")) }
                        answers = runCatching { session.core.answers(id) }.getOrNull() ?: answers
                        busy = false
                    }
                }.padding(horizontal = 12.dp, vertical = 8.dp),
                color = if (on) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}

/** Reactions beyond a like. */
val REACTIONS = listOf("❤️", "🤙", "😂", "🔥", "👀", "💜", "🫂", "👍", "🙏", "💯", "😢", "🎉")

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReactionPicker(close: () -> Unit, pick: (String) -> Unit) {
    AlertDialog(
        onDismissRequest = close,
        title = { Text("React") },
        text = {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for (r in REACTIONS) Text(r, Modifier.clip(CircleShape).clickable { pick(r) }.padding(10.dp), fontSize = 28.sp)
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = close) { Text("Cancel") } },
    )
}

/** Edit your profile. */
@Composable
fun EditProfileScreen() {
    val session = LocalSession.current
    val context = LocalContext.current
    var fields by remember { mutableStateOf<ProfileFields?>(null) }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { runCatching { session.core.myProfile() }.onSuccess { fields = it }.onFailure { error = it.said("Couldn't load your profile") } }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        val f = fields
        Top("Your profile") {
            if (f != null) TextButton(enabled = !busy, onClick = {
                busy = true
                error = ""
                session.scope.launch {
                    runCatching { session.core.saveProfile(f) }
                        .onSuccess { context.say("Profile saved"); session.back() }
                        .onFailure { error = it.said("That didn't save") }
                    busy = false
                }
            }) { Text(if (busy) "Saving…" else "Save") }
        }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (error.isNotEmpty()) Text(error, color = Skin.danger)
            if (f == null) {
                if (error.isEmpty()) Text("Loading…", color = Skin.muted)
                return@Column
            }
            val field: @Composable (String, String, String, Boolean, (String) -> ProfileFields) -> Unit = { label, value, hint, single, set ->
                OutlinedTextField(value, { fields = set(it) }, Modifier.fillMaxWidth(), label = { Text(label) }, singleLine = single, supportingText = if (hint.isEmpty()) null else ({ Text(hint) }))
            }
            field("Name", f.name, "", true) { f.copy(name = it) }
            field("About you", f.about, "", false) { f.copy(about = it) }
            field("Picture", f.picture, "The web address of a picture (https://…).", true) { f.copy(picture = it) }
            field("Banner", f.banner, "", true) { f.copy(banner = it) }
            field("Website", f.website, "", true) { f.copy(website = it) }
            field("Verified name", f.nip05, "Like you@example.com, if a site vouches for you.", true) { f.copy(nip05 = it) }
            field("Lightning address", f.lud16, "Where zaps to you are paid.", true) { f.copy(lud16 = it) }
            Text("Anything other apps keep in your profile that isn't shown here stays as it is.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Who someone follows, or who follows them. */
@Composable
fun PeopleScreen(pubkey: String, followers: Boolean) {
    val session = LocalSession.current
    var people by remember { mutableStateOf<List<Follower>?>(null) }
    LaunchedEffect(pubkey, followers) { people = runCatching { session.core.followList(pubkey, followers) }.getOrDefault(emptyList()) }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Top(if (followers) "Followers" else "Following")
        val list = people
        if (list == null) Text("Looking…", Modifier.padding(20.dp), color = Skin.muted)
        else if (list.isEmpty()) Text(if (followers) "No followers found on your relays." else "Not following anyone yet.", Modifier.padding(20.dp), color = Skin.muted)
        else LazyColumn(Modifier.fillMaxSize()) {
            if (followers) item { Text("Followers are the ones your relays know about: there may be more.", Modifier.padding(horizontal = 16.dp, vertical = 8.dp), color = Skin.muted, style = MaterialTheme.typography.bodySmall) }
            items(list, key = { it.pubkey }) { p ->
                Row(
                    Modifier.fillMaxWidth().clickable { session.open(Screen.Profile(p.pubkey)) }.padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Box(Modifier.size(40.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
                        // Pictures load for people you follow.
                        if (p.picture.isNotEmpty() && (p.youFollow || Skin.strangerMedia)) AsyncImage(p.picture, null, Modifier.size(40.dp), contentScale = ContentScale.Crop)
                        else Text(p.name.take(1).uppercase(), color = Skin.muted)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(p.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val notes = listOfNotNull("you follow".takeIf { p.youFollow }, "follows you".takeIf { p.followsYou })
                        if (notes.isNotEmpty()) Text(notes.joinToString(" · "), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                    }
                }
            }
        }
    }
}

/** Write and publish an article (markdown). */
@Composable
fun ArticleWriter() {
    val session = LocalSession.current
    var title by remember { mutableStateOf("") }
    var summary by remember { mutableStateOf("") }
    var image by remember { mutableStateOf("") }
    var tags by remember { mutableStateOf("") }
    var body by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    val started = title.isNotBlank() || body.isNotBlank()
    androidx.activity.compose.BackHandler(enabled = started && !leaving) { leaving = true }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { if (started) leaving = true else session.back() }) { Text("‹", style = MaterialTheme.typography.headlineSmall, color = Skin.muted) }
            Text("Article", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            Button(enabled = !busy && title.isNotBlank() && body.isNotBlank(), onClick = {
                busy = true
                error = ""
                session.scope.launch {
                    runCatching { session.core.publishArticle(title, summary, image, tags.split(' ', ',').filter { it.isNotBlank() }, body) }
                        .onSuccess { at -> session.back(); session.open(Screen.Article(at)) }
                        .onFailure { error = it.said("That didn't publish") }
                    busy = false
                }
            }) { Text(if (busy) "Publishing…" else "Publish") }
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (error.isNotEmpty()) Text(error, color = Skin.danger)
            OutlinedTextField(title, { title = it.take(200) }, Modifier.fillMaxWidth(), label = { Text("Title") }, singleLine = true)
            OutlinedTextField(summary, { summary = it.take(400) }, Modifier.fillMaxWidth(), label = { Text("Summary (optional)") }, maxLines = 3)
            OutlinedTextField(body, { body = it }, Modifier.fillMaxWidth().heightIn(min = 260.dp), label = { Text("Your article") }, supportingText = { Text("Markdown: # Heading, **bold**, *italic*, [link](https://…), - lists, > quotes.") })
            OutlinedTextField(image, { image = it.trim() }, Modifier.fillMaxWidth(), label = { Text("Picture at the top (optional, https://…)") }, singleLine = true)
            OutlinedTextField(tags, { tags = it }, Modifier.fillMaxWidth(), label = { Text("Hashtags (optional)") }, singleLine = true)
            Text("Articles written here aren't kept as drafts yet: publish, or copy your text before leaving.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
    if (leaving) AlertDialog(
        onDismissRequest = { leaving = false },
        title = { Text("Leave without publishing?") },
        text = { Text("What you've written here will be lost.") },
        confirmButton = { TextButton(onClick = { leaving = false; session.back() }) { Text("Leave", color = Skin.danger) } },
        dismissButton = { TextButton(onClick = { leaving = false }) { Text("Keep writing") } },
    )
}

/** The accounts on this phone: switch between them, or add another. */
@Composable
fun AccountsPage() {
    val session = LocalSession.current
    var accounts by remember { mutableStateOf<List<Account>>(emptyList()) }
    var round by remember { mutableIntStateOf(0) }
    LaunchedEffect(round) { accounts = session.core.accounts() }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Top("Accounts")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (a in accounts) {
                Row(
                    Modifier.fillMaxWidth().border(1.dp, if (a.active) Skin.accent else Skin.line).clickable(enabled = !a.active) { session.switchTo(a.pubkey) }.padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(a.name.ifEmpty { a.npub.take(16) + "…" }, style = MaterialTheme.typography.titleMedium)
                        Text(a.npub.take(14) + "…" + a.npub.takeLast(6), color = Skin.muted, style = MaterialTheme.typography.labelSmall)
                    }
                    Text(if (a.active) "In use" else "Switch", color = if (a.active) Skin.muted else Skin.link, style = MaterialTheme.typography.labelLarge)
                }
            }
            TextButton(onClick = { session.addAccount() }) { Text("+ Add another account") }
            Text("Each account keeps its own decks, messages and wallet. Switching asks that account's signer again.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}
