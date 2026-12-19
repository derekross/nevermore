package app.nevermore

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.NoiseSuppressor
import android.os.IBinder
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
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
import androidx.core.content.ContextCompat
import coil3.compose.AsyncImage
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Mobile
import uniffi.nm_mobile.OnStage
import uniffi.nm_mobile.RoomSink
import uniffi.nm_mobile.RoomState
import java.text.DateFormat
import java.util.Date
import kotlin.concurrent.thread

private const val RATE = 48_000

/**
 * A room you have open: its state, and the phone's half of its sound (the
 * speaker, and your microphone while you're on stage). It outlives the
 * screen, so a room keeps playing while you read something else.
 */
class LiveRoom(val address: String, core: Mobile, private val context: Context) : RoomSink {
    val state = MutableStateFlow<RoomState?>(null)
    val session = core.openRoom(address, this)
    private var track: AudioTrack? = null
    @Volatile private var recording = false
    private var recorder: Thread? = null
    private var serving = ""

    /** Called from the core's threads, often: keep it quick. */
    override fun changed() {
        val now = session.snapshot()
        state.value = now
        sync(now)
    }

    override fun audio(pcm: ByteArray) {
        // Never wait here: this is the core's audio clock.
        track?.write(pcm, 0, pcm.size, AudioTrack.WRITE_NON_BLOCKING)
    }

    @Synchronized
    private fun sync(now: RoomState) {
        val inRoom = now.state == "listening" || now.state == "speaking" || now.state == "joining"
        if (inRoom && track == null) {
            track = AudioTrack.Builder()
                .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                // A fifth of a second of room: enough to ride out a late frame.
                .setBufferSizeInBytes(maxOf(AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT), RATE * 2 / 5))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .build().also { it.play() }
        } else if (!inRoom && track != null) {
            track?.release()
            track = null
        }
        val speaking = now.state == "speaking"
        if (speaking && !recording) startMic() else if (!speaking && recording) stopMic()
        // The service keeps the room alive behind the screen; its kind follows what you're doing.
        val want = if (!inRoom) "" else if (speaking) "speak" else "listen"
        if (want != serving) {
            serving = want
            val intent = Intent(context, RoomService::class.java).putExtra("title", now.title).putExtra("mic", speaking)
            if (want.isEmpty()) context.stopService(intent) else runCatching { ContextCompat.startForegroundService(context, intent) }
        }
    }

    @SuppressLint("MissingPermission")
    private fun startMic() {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return
        recording = true
        recorder = thread(name = "room-mic") {
            val size = maxOf(AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT), 3840)
            // The "talking to someone" source: the phone takes its own speaker's sound back out.
            val mic = runCatching { AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, size) }.getOrNull()
            if (mic == null || mic.state != AudioRecord.STATE_INITIALIZED) { recording = false; return@thread }
            val echo = if (AcousticEchoCanceler.isAvailable()) AcousticEchoCanceler.create(mic.audioSessionId)?.also { it.enabled = true } else null
            val noise = if (NoiseSuppressor.isAvailable()) NoiseSuppressor.create(mic.audioSessionId)?.also { it.enabled = true } else null
            // 20 ms at a time.
            val frame = ByteArray(1920)
            mic.startRecording()
            while (recording) {
                val n = mic.read(frame, 0, frame.size)
                if (n > 0) session.mic(if (n == frame.size) frame.copyOf() else frame.copyOf(n))
                else if (n < 0) break
            }
            mic.stop()
            echo?.release()
            noise?.release()
            mic.release()
        }
    }

    private fun stopMic() {
        recording = false
        recorder = null
    }

    fun close() {
        session.leave()
        synchronized(this) {
            stopMic()
            track?.release()
            track = null
            if (serving.isNotEmpty()) context.stopService(Intent(context, RoomService::class.java))
            serving = ""
        }
    }
}

/** The room you're in, if any: one at a time. */
object Rooms {
    var current by mutableStateOf<LiveRoom?>(null)
        private set

    /** The room at `address`: the one you're in, or a new one (leaving any other). */
    fun of(context: Context, core: Mobile, address: String): LiveRoom {
        current?.let { if (it.address == address) return it else it.close() }
        return LiveRoom(address, core, context.applicationContext).also { current = it }
    }

    fun leave() {
        current?.close()
        current = null
    }
}

/**
 * Keeps an audio room going with the screen off or another app in front,
 * and says so in the notification shade, with a way out.
 */
class RoomService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == "leave") {
            Rooms.leave()
            stopSelf()
            return START_NOT_STICKY
        }
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel("room", "Audio rooms", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 1, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val leave = PendingIntent.getService(this, 2, Intent(this, RoomService::class.java).setAction("leave"), PendingIntent.FLAG_IMMUTABLE)
        val mic = intent?.getBooleanExtra("mic", false) == true
        val notice = Notification.Builder(this, "room")
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(intent?.getStringExtra("title")?.ifEmpty { null } ?: "Audio room")
            .setContentText(if (mic) "You're on stage. Your microphone is on." else "Listening")
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Leave", leave).build())
            .build()
        val kind = if (mic) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
        runCatching {
            if (android.os.Build.VERSION.SDK_INT >= 30) startForeground(7, notice, kind) else startForeground(7, notice)
        }.onFailure { stopSelf() }
        return START_NOT_STICKY
    }
}

@Composable
private fun Face(name: String, picture: String, show: Boolean, ring: Boolean, dim: Boolean) {
    Box(
        Modifier.size(54.dp).clip(CircleShape).background(Skin.raised).border(2.dp, if (ring) Skin.accent else Skin.line, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (picture.isNotEmpty() && show) AsyncImage(picture, null, Modifier.size(54.dp), contentScale = ContentScale.Crop, alpha = if (dim) 0.45f else 1f)
        else Text(name.take(1).uppercase(), color = Skin.muted, style = MaterialTheme.typography.titleMedium)
    }
}

/** An audio room: who's on stage, who's listening, and your part in it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun RoomPanel(address: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    val room = remember(address) { Rooms.of(context, session.core, address) }
    val state by room.state.collectAsState()
    var error by remember { mutableStateOf("") }
    var managing by remember { mutableStateOf<String?>(null) }
    var ending by remember { mutableStateOf(false) }
    LaunchedEffect(room) { if (room.state.value == null || room.state.value?.state == "idle") runCatching { room.session.preview() } }
    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) session.scope.launch { room.session.setSpeaking(true) }
        else { error = "Nevermore needs the microphone to let you speak. Allow it in the phone's settings for this app."; context.openAppSettings() }
    }
    val s = state
    Column(Modifier.fillMaxWidth().background(Skin.raised).padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (s == null) { Text("Finding the room…", color = Skin.muted); return@Column }
        val inRoom = s.state == "listening" || s.state == "speaking"
        Text(
            when {
                s.ended -> "This room has ended."
                s.planned -> "Starts " + DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(s.starts.toLong() * 1000))
                s.state == "joining" -> "Joining…"
                s.state == "speaking" -> if (s.muted) "You're on stage, muted." else "You're on stage. Your microphone is on."
                s.state == "listening" -> "Listening"
                else -> "You're not in the room."
            },
            color = if (s.state == "speaking" && !s.muted) Skin.accent else Skin.muted, style = MaterialTheme.typography.labelLarge,
        )
        val shown = s.error.ifEmpty { error }
        if (shown.isNotEmpty()) Text(shown, color = Skin.danger, style = MaterialTheme.typography.bodySmall)

        // The stage.
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            for (p in s.stage) Column(
                Modifier.width(64.dp).clickable { if (s.isHost && p.role != "host") managing = p.pubkey else session.open(Screen.Profile(p.pubkey)) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Face(p.name, p.picture, p.followed || Skin.strangerMedia, p.speaking, inRoom && !p.online)
                Text(p.name, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(if (p.muted) "muted" else p.role, color = Skin.muted, style = MaterialTheme.typography.labelSmall)
            }
        }
        if (s.audience.isNotEmpty()) {
            val hands = s.audience.filter { it.hand }
            Text("${s.audience.size} listening" + if (hands.isNotEmpty()) " · ${hands.size} with a hand up" else "", color = Skin.muted, style = MaterialTheme.typography.labelMedium)
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                // Raised hands first.
                for (p in hands + s.audience.filter { !it.hand }) Text(
                    (if (p.hand) "✋ " else "") + p.name,
                    Modifier.clickable { if (s.isHost) managing = p.pubkey else session.open(Screen.Profile(p.pubkey)) }.padding(vertical = 4.dp),
                    color = if (p.hand) Skin.text else Skin.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1,
                )
            }
        }

        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            when {
                s.ended -> {}
                s.planned -> if (s.isHost) Button(onClick = { session.scope.launch { runCatching { room.session.goLive() }.onFailure { error = it.said("That didn't start") } } }) { Text("Start now") }
                !inRoom && s.state != "joining" -> Button(onClick = { error = ""; session.scope.launch { room.session.join() } }) { Text("Join and listen") }
                else -> {
                    if (s.state == "speaking") {
                        Button(onClick = { session.scope.launch { room.session.setMuted(!s.muted) } }) { Text(if (s.muted) "Unmute" else "Mute") }
                        OutlinedButton(onClick = { session.scope.launch { room.session.setSpeaking(false) } }) { Text("Leave the stage") }
                    } else if (s.canSpeak) {
                        Button(enabled = s.state == "listening", onClick = {
                            error = ""
                            if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) session.scope.launch { room.session.setSpeaking(true) }
                            else askMic.launch(Manifest.permission.RECORD_AUDIO)
                        }) { Text("Go on stage") }
                    } else {
                        OutlinedButton(onClick = { session.scope.launch { room.session.setHand(!s.hand) } }) { Text(if (s.hand) "Lower hand" else "✋ Raise hand") }
                    }
                    OutlinedButton(onClick = { Rooms.leave(); session.back() }) { Text("Leave") }
                }
            }
            if (s.isHost && !s.ended && !s.planned) TextButton(onClick = { ending = true }) { Text("End room", color = Skin.danger) }
        }
        if (inRoom) Text(
            if (s.present) "People can see you're here.  Hide" else "You're listening unseen.  Show that I'm here",
            Modifier.clickable { session.scope.launch { room.session.setPresent(!s.present) } },
            color = Skin.muted, style = MaterialTheme.typography.labelSmall,
        )
        if (s.state == "speaking") Text("Headphones stop the room hearing itself through your phone.", color = Skin.muted, style = MaterialTheme.typography.labelSmall)
    }

    // Host: someone's part in the room.
    val who = managing
    if (who != null && s != null) {
        val onStage: OnStage? = s.stage.firstOrNull { it.pubkey == who }
        val name = onStage?.name ?: s.audience.firstOrNull { it.pubkey == who }?.name ?: ""
        val set: (String) -> Unit = { role ->
            managing = null
            session.scope.launch { runCatching { room.session.setRole(who, role) }.onFailure { error = it.said("That didn't go through") } }
        }
        AlertDialog(
            onDismissRequest = { managing = null },
            title = { Text(name) },
            text = {
                Column {
                    if (onStage == null) TextButton(onClick = { set("speaker") }) { Text("Invite to speak") }
                    if (onStage != null && onStage.role != "admin") TextButton(onClick = { set("admin") }) { Text("Make a moderator") }
                    if (onStage != null) TextButton(onClick = { set("") }) { Text("Take off the stage", color = Skin.danger) }
                    TextButton(onClick = { managing = null; session.open(Screen.Profile(who)) }) { Text("See their profile") }
                }
            },
            confirmButton = { TextButton(onClick = { managing = null }) { Text("Close") } },
        )
    }
    if (ending) AlertDialog(
        onDismissRequest = { ending = false },
        title = { Text("End the room?") },
        text = { Text("Everyone is disconnected and the room closes.") },
        confirmButton = {
            TextButton(onClick = {
                ending = false
                session.scope.launch { runCatching { room.session.endRoom() }.onFailure { error = it.said("That didn't go through") } }
            }) { Text("End it", color = Skin.danger) }
        },
        dismissButton = { TextButton(onClick = { ending = false }) { Text("Keep it open") } },
    )
}

/** A strip shown over the app while you're in a room and looking at something else. */
@Composable
fun RoomStrip() {
    val session = LocalSession.current
    val room = Rooms.current ?: return
    val state by room.state.collectAsState()
    val s = state ?: return
    if (s.state != "listening" && s.state != "speaking") return
    if ((session.stack.lastOrNull()?.screen as? Screen.Stream)?.address == room.address) return
    Row(
        Modifier.fillMaxWidth().background(Skin.raised).clickable { session.open(Screen.Stream(room.address)) }.padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.mic, if (s.state == "speaking" && !s.muted) Skin.accent else Skin.muted, 18.dp)
        Text("  " + s.title.ifEmpty { "Audio room" }, Modifier.weight(1f), style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        TextButton(onClick = { Rooms.leave() }) { Text("Leave") }
    }
}

/** Start an audio room: now, or later. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NewRoomScreen() {
    val session = LocalSession.current
    var title by remember { mutableStateOf("") }
    var summary by remember { mutableStateOf("") }
    var tags by remember { mutableStateOf("") }
    // Hours from now; 0 is now.
    var hours by remember { mutableStateOf(0) }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var cover by remember { mutableStateOf("") }
    val (pickCover, sendingCover) = rememberPictureUpload({ error = it }) { cover = it }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text("Audio room", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            Button(enabled = !busy && title.isNotBlank(), onClick = {
                busy = true
                error = ""
                val starts = if (hours == 0) 0uL else (System.currentTimeMillis() / 1000 + hours * 3600L).toULong()
                session.scope.launch {
                    runCatching { session.core.createRoom(title, summary, cover, tags, starts) }
                        .onSuccess { session.back(); session.open(Screen.Stream(it)) }
                        .onFailure { error = it.said("The room didn't start") }
                    busy = false
                }
            }) { Text(if (busy) "Working…" else if (hours == 0) "Start room" else "Schedule") }
        }
        HorizontalDivider()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (error.isNotEmpty()) Text(error, color = Skin.danger)
            OutlinedTextField(title, { title = it.take(120) }, Modifier.fillMaxWidth(), label = { Text("What's the room about?") }, singleLine = true, keyboardOptions = Prose)
            OutlinedTextField(summary, { summary = it.take(400) }, Modifier.fillMaxWidth(), label = { Text("A line more (optional)") }, maxLines = 3, keyboardOptions = Prose)
            OutlinedTextField(tags, { tags = it }, Modifier.fillMaxWidth(), label = { Text("Hashtags (optional)") }, singleLine = true)
            Text("When", color = Skin.muted, style = MaterialTheme.typography.labelLarge)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((h, label) in listOf(0 to "Now", 1 to "In an hour", 3 to "In 3 hours", 24 to "This time tomorrow")) Text(
                    label,
                    Modifier.border(1.dp, if (hours == h) Skin.accent else Skin.line).clickable { hours = h }.padding(horizontal = 12.dp, vertical = 8.dp),
                    color = if (hours == h) Skin.text else Skin.muted, style = MaterialTheme.typography.labelLarge,
                )
            }
            if (cover.isNotEmpty()) AsyncImage(cover, null, Modifier.fillMaxWidth(), contentScale = ContentScale.FillWidth)
            TextButton(enabled = !sendingCover, onClick = pickCover) { Text(if (sendingCover) "Uploading…" else if (cover.isEmpty()) "Add a cover picture" else "Change the cover") }
            Text("The room is public: anyone can listen, and you choose who speaks. It runs on your audio server, or Nests' if you haven't chosen one.", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}
