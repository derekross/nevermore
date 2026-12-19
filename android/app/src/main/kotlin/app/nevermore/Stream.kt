package app.nevermore

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.nm_mobile.ChatLine
import uniffi.nm_mobile.Stream

/**
 * A live stream (played here) or an audio room (its chat here; listening is
 * on the web for now), with the chat underneath.
 */
@Composable
fun StreamScreen(address: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    val browser = LocalUriHandler.current
    var stream by remember(address) { mutableStateOf<Stream?>(null) }
    var error by remember(address) { mutableStateOf("") }
    var chat by remember(address) { mutableStateOf<List<ChatLine>>(emptyList()) }
    var text by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    LaunchedEffect(address) {
        try {
            stream = session.core.stream(address)
        } catch (e: Exception) {
            error = e.said("Couldn't open that stream")
        }
    }
    // The chat is read while the stream is on screen (the sound of one
    // playing in the background doesn't need it).
    var asked by remember(address) { mutableStateOf(false) }
    WhileShown(address) {
        while (true) {
            if (stream == null) { delay(300); if (error.isNotEmpty()) return@WhileShown; continue }
            // Ask the stream's relays once; after that read what arrives.
            val fresh = !asked
            asked = true
            val now = runCatching { session.core.streamChat(address, fresh) }.getOrNull()
            if (now != null && (now.size != chat.size || now.lastOrNull()?.id != chat.lastOrNull()?.id || now.map { it.name } != chat.map { it.name })) {
                val atEnd = list.layoutInfo.visibleItemsInfo.lastOrNull()?.index?.let { it >= chat.size - 2 } ?: true
                chat = now
                if (atEnd && now.isNotEmpty()) list.scrollToItem(now.size - 1)
            }
            delay(4000)
        }
    }
    val s = stream
    // The player moves between the page, full screen and the small window without starting again.
    val stage = remember(address) { Playing() }
    val activity = context as? android.app.Activity
    DisposableEffect(stage) {
        Playing.current = stage
        onDispose { if (Playing.current === stage) Playing.current = null }
    }
    // Leaving the app while it plays keeps it in a small window (Android 12+ does this by itself once told).
    LaunchedEffect(stage.playing) {
        if (android.os.Build.VERSION.SDK_INT >= 31) runCatching {
            activity?.setPictureInPictureParams(
                android.app.PictureInPictureParams.Builder().setAspectRatio(android.util.Rational(16, 9)).setAutoEnterEnabled(stage.playing).build(),
            )
        }
    }
    // Full screen: sideways, without the status and navigation bars.
    DisposableEffect(stage.full) {
        val window = activity?.window
        if (stage.full && window != null) {
            activity.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            androidx.core.view.WindowCompat.getInsetsController(window, window.decorView).apply {
                systemBarsBehavior = androidx.core.view.WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(androidx.core.view.WindowInsetsCompat.Type.systemBars())
            }
        }
        onDispose {
            if (window != null) {
                activity.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                androidx.core.view.WindowCompat.getInsetsController(window, window.decorView).show(androidx.core.view.WindowInsetsCompat.Type.systemBars())
            }
        }
    }
    androidx.activity.compose.BackHandler(enabled = stage.full) { stage.full = false }
    val video = remember(address) { movableContentOf { url: String, start: Boolean -> Video(url, start = start, label = "▶  Watch", stream = stage) } }
    val watchable = s != null && !s.room && s.status != "ended" && s.video.isNotEmpty()
    if (stage.fills && s != null && watchable) {
        Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.Black), contentAlignment = Alignment.Center) { video(s.video, true) }
        return
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text(
                s?.title?.ifEmpty { null } ?: if (s?.room == true) "Audio room" else "Live stream",
                Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (s != null) TextButton(onClick = {
                context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, s.web), null))
            }) { Text("Share") }
        }
        HorizontalDivider()
        if (s == null) {
            Text(if (error.isEmpty()) "Finding the stream…" else error, Modifier.padding(20.dp), color = if (error.isEmpty()) Skin.muted else Skin.danger)
            return@Column
        }
        when {
            s.room -> RoomPanel(address)
            s.status == "ended" -> Text("This stream has ended.", Modifier.fillMaxWidth().background(Skin.raised).padding(16.dp), color = Skin.muted)
            s.video.isEmpty() -> Text(
                if (s.status == "planned") "This stream hasn't started yet." else "This stream doesn't say where its video is.",
                Modifier.fillMaxWidth().background(Skin.raised).padding(16.dp), color = Skin.muted,
            )
            // A stranger's stream plays when you ask: playing it tells its server you're here.
            else -> video(s.video, s.trusted)
        }
        Column(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(s.host, Modifier.clickable { session.open(Screen.Profile(s.hostPubkey)) }, color = Skin.link, style = MaterialTheme.typography.titleSmall)
                val detail = buildList {
                    if (s.status == "live") add("live")
                    if (s.viewers > 0u) add("${s.viewers} here")
                }
                if (detail.isNotEmpty()) Text("  ·  ${detail.joinToString(" · ")}", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                Box(Modifier.weight(1f))
                var zapping by remember { mutableStateOf(false) }
                Text("⚡ Zap", Modifier.clickable { zapping = true }.padding(horizontal = 10.dp, vertical = 12.dp), color = Skin.link, style = MaterialTheme.typography.labelLarge)
                if (zapping) ZapDialog(s.hostPubkey, s.host, null, { zapping = false })
            }
            if (s.publishedBy.isNotEmpty()) Text("Published by ${s.publishedBy}, who names ${s.host} as host. ${s.host} hasn't confirmed it.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
            if (s.summary.isNotEmpty()) Text(s.summary, color = Skin.muted, style = MaterialTheme.typography.bodySmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
            if (s.goal.isNotEmpty() && s.goalTarget > 0u) {
                Text("${s.goal}: ${s.goalRaised} of ${s.goalTarget} sats", style = MaterialTheme.typography.labelMedium)
                Box(Modifier.fillMaxWidth().height(4.dp).background(Skin.line)) {
                    Box(Modifier.fillMaxWidth((s.goalRaised.toFloat() / s.goalTarget.toFloat()).coerceIn(0f, 1f)).fillMaxHeight().background(Skin.accent))
                }
            }
        }
        HorizontalDivider()
        LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 14.dp), state = list, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (chat.isEmpty()) item { Text("No chat yet.", Modifier.padding(top = 12.dp), color = Skin.muted) }
            items(chat, key = { it.id }) { line ->
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(color = if (line.sats > 0u) Skin.accent else Skin.link)) {
                            append(if (line.sats > 0u) "⚡ ${line.name} zapped ${line.sats}" else line.name)
                        }
                        if (line.text.isNotEmpty()) append("  ${line.text}")
                    },
                    Modifier.clickable { session.open(Screen.Profile(line.pubkey)) },
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        if (s.status != "ended") Row(Modifier.padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(text, { text = it.take(500) }, Modifier.weight(1f), placeholder = { Text("Say something") }, maxLines = 3, keyboardOptions = Prose)
            TextButton(enabled = text.isNotBlank() && !sending, onClick = {
                sending = true
                session.scope.launch {
                    runCatching { session.core.sendStreamChat(address, text) }
                        .onSuccess {
                            text = ""
                            runCatching { session.core.streamChat(address, false) }.getOrNull()?.let { chat = it; if (it.isNotEmpty()) list.scrollToItem(it.size - 1) }
                        }
                        .onFailure { context.say(it.said("That didn't send")) }
                    sending = false
                }
            }) { Text("Send") }
        }
    }
}
