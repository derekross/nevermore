package app.nevermore

import android.Manifest
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.Build
import android.os.SystemClock
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay
import java.io.File
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * A finished voice recording (m4a, in the app's private cache), and how
 * loud it was as it went (0–100), for drawing it.
 */
class Recording(val file: File, val millis: Long, val levels: List<Int> = emptyList())

/** The longest voice note (the core refuses longer than ten minutes). */
private const val LONGEST_MS = 5 * 60 * 1000L

/** How many bars the recorder draws. */
private const val BARS = 56

/** Quieter than this at its loudest, a recording is as good as silent. */
private const val HEARD = 400

private fun clock(ms: Long) = "${ms / 60000}:${"%02d".format(ms / 1000 % 60)}"

/** A microphone reading (0–32767) as a bar's height (0–100): loudness as the ear takes it. */
private fun level(amplitude: Int): Int {
    if (amplitude <= 0) return 0
    val db = 20 * log10(amplitude / 32767.0)
    return ((db + 48) / 48 * 100).roundToInt().coerceIn(0, 100)
}

/** A whole recording's levels as `n` bars. */
private fun fitted(levels: List<Int>, n: Int): List<Int> {
    if (levels.isEmpty()) return List(n) { 30 }
    return List(n) { i ->
        val a = i * levels.size / n
        val b = max(a + 1, (i + 1) * levels.size / n)
        levels.subList(a, b).average().roundToInt()
    }
}

/**
 * Sound drawn as bars, lit up to `progress` (0–1). With `onSeek`, a tap
 * jumps there; `drag` lets a finger slide along it too (not in a column,
 * where a sideways slide changes column).
 */
@Composable
fun Waveform(
    bars: List<Int>,
    progress: Float,
    modifier: Modifier = Modifier,
    lit: Color = Skin.accent,
    rest: Color = Skin.muted.copy(alpha = 0.45f),
    drag: Boolean = false,
    onSeek: ((Float) -> Unit)? = null,
) {
    val seek = rememberUpdatedState(onSeek)
    val taps = if (onSeek == null) Modifier else Modifier
        .pointerInput(Unit) { detectTapGestures { seek.value?.invoke((it.x / size.width).coerceIn(0f, 1f)) } }
        .then(
            if (!drag) Modifier else Modifier.pointerInput(Unit) {
                detectHorizontalDragGestures { change, _ -> seek.value?.invoke((change.position.x / size.width).coerceIn(0f, 1f)) }
            },
        )
    Canvas(modifier.then(taps)) {
        val n = bars.size
        if (n == 0) return@Canvas
        val gap = 2.dp.toPx()
        val w = ((size.width - gap * (n - 1)) / n).coerceAtLeast(1f)
        for ((i, v) in bars.withIndex()) {
            // (Silence is a dot, not nothing.)
            val h = (size.height * v.coerceIn(0, 100) / 100f).coerceAtLeast(w)
            val x = i * (w + gap) + w / 2
            drawLine(
                if ((i + 0.5f) / n <= progress) lit else rest,
                Offset(x, (size.height - h) / 2 + w / 2), Offset(x, (size.height + h) / 2 - w / 2),
                strokeWidth = w, cap = StrokeCap.Round,
            )
        }
    }
}

/** A round button with an icon in it. */
@Composable
fun RoundPress(
    glyph: String, label: String, size: Dp,
    fill: Color = Skin.accent, tint: Color = Skin.onAccent, solid: Boolean = true, enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Box(
        Modifier.size(size).clip(CircleShape).background(if (enabled) fill else Skin.line)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(glyph, tint, size * 0.42f, filled = solid) }
}

/** Record a voice note, listen back, record again. */
@Composable
fun VoiceTab(modifier: Modifier, enabled: Boolean, recording: Recording?, set: (Recording?) -> Unit) {
    val context = LocalContext.current
    val view = LocalView.current
    var recorder by remember { mutableStateOf<MediaRecorder?>(null) }
    var began by remember { mutableLongStateOf(0L) }
    var elapsed by remember { mutableLongStateOf(0L) }
    var error by remember { mutableStateOf("") }
    var refused by remember { mutableStateOf(false) }
    // What the microphone heard, as it went; and the loudest of it.
    val levels = remember { mutableStateListOf<Int>() }
    var loudest by remember { mutableIntStateOf(0) }
    // Listening back.
    var player by remember { mutableStateOf<MediaPlayer?>(null) }
    var playing by remember { mutableStateOf(false) }
    var at by remember { mutableFloatStateOf(0f) }
    val file = remember { File(context.cacheDir, "voice-${System.currentTimeMillis()}.m4a") }

    val hush = {
        player?.release()
        player = null
        playing = false
        at = 0f
    }
    // (Named apart from the recorder's and the player's own start and stop: inside
    // `apply`, a local of the same name is the one that gets called.)
    val finish = {
        recorder?.let { r ->
            val ms = SystemClock.elapsedRealtime() - began
            // Stopping right after starting throws: nothing was recorded.
            val ok = runCatching { r.stop() }.isSuccess
            r.release()
            recorder = null
            when {
                !ok || ms <= 500 -> { file.delete(); levels.clear(); error = "That was too short to keep." }
                else -> {
                    if (loudest < HEARD) error = "That came out silent. If another app is using the microphone, close it and record again."
                    set(Recording(file, ms, levels.toList()))
                }
            }
        }
    }
    val record = {
        error = ""
        hush()
        set(null)
        levels.clear()
        loudest = 0
        try {
            @Suppress("DEPRECATION")
            val r = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(context) else MediaRecorder()
            r.setAudioSource(MediaRecorder.AudioSource.MIC)
            r.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            r.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            r.setAudioChannels(1)
            r.setAudioSamplingRate(44100)
            r.setAudioEncodingBitRate(64000)
            r.setOutputFile(file.absolutePath)
            r.prepare()
            r.start()
            began = SystemClock.elapsedRealtime()
            elapsed = 0
            recorder = r
        } catch (e: Exception) {
            error = "Couldn't start recording. Another app may be using the microphone."
        }
    }
    val listen = { made: Recording ->
        val p = player
        when {
            p == null -> try {
                error = ""
                player = MediaPlayer().apply {
                    // (As media, so the phone's media volume is the one that counts.)
                    setAudioAttributes(
                        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
                    )
                    setDataSource(made.file.absolutePath)
                    // At the end: back to the start, ready to play again.
                    setOnCompletionListener { playing = false; at = 0f; runCatching { it.seekTo(0) } }
                    prepare()
                }.also { it.start() }
                playing = true
            } catch (e: Exception) {
                hush()
                error = "That recording wouldn't play. Record it again."
            }
            playing -> { p.pause(); playing = false }
            else -> { p.start(); playing = true }
        }
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) record() else { error = "Nevermore needs the microphone to record a voice note. Allow it in the phone's settings for this app."; refused = true }
    }
    // The clock, the levels, and the limit.
    LaunchedEffect(recorder) {
        while (true) {
            val r = recorder ?: break
            elapsed = SystemClock.elapsedRealtime() - began
            val heard = runCatching { r.maxAmplitude }.getOrDefault(0)
            loudest = max(loudest, heard)
            levels.add(level(heard))
            if (elapsed >= LONGEST_MS) finish()
            delay(70)
        }
    }
    // Where listening has got to.
    LaunchedEffect(player, playing) {
        while (playing) {
            player?.let { p -> runCatching { at = (p.currentPosition.toFloat() / p.duration.coerceAtLeast(1)).coerceIn(0f, 1f) } }
            delay(40)
        }
    }
    // The screen stays on while you talk.
    DisposableEffect(recorder != null) {
        view.keepScreenOn = recorder != null
        onDispose { view.keepScreenOn = false }
    }
    // Leaving the composer mid-recording lets go of the microphone.
    DisposableEffect(Unit) {
        onDispose {
            recorder?.let { runCatching { it.stop() }; it.release() }
            player?.release()
        }
    }

    val live = recorder != null
    val bars = when {
        // The newest sound comes in from the right.
        live -> List(max(0, BARS - levels.size)) { 0 } + levels.takeLast(BARS)
        recording != null -> remember(recording) { fitted(recording.levels, BARS) }
        else -> remember { List(BARS) { 0 } }
    }
    val pulse by rememberInfiniteTransition(label = "recording").animateFloat(0f, 1f, infiniteRepeatable(tween(1200), RepeatMode.Restart), label = "pulse")

    Column(
        modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // The sound itself: scrolling in as you talk, then the whole of it to play and jump about in.
        Column(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).background(Skin.raised)
                .border(1.dp, if (live) Skin.danger.copy(alpha = 0.6f) else Skin.line, MaterialTheme.shapes.medium)
                .padding(horizontal = 16.dp, vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Waveform(
                bars, if (live) 1f else if (recording != null) at else 0f,
                Modifier.fillMaxWidth().height(88.dp).semantics {
                    contentDescription = if (live) "Recording" else if (recording != null) "Your recording. Tap to jump to a place in it." else "Nothing recorded yet"
                },
                lit = if (live) Skin.danger else Skin.accent,
                drag = true,
                onSeek = if (recording != null && player != null) ({ to ->
                    player?.let { p -> runCatching { p.seekTo((to * p.duration).toInt()); at = to } }
                }) else null,
            )
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (live) Box(Modifier.size(10.dp).graphicsLayer { alpha = 1f - 0.7f * pulse }.background(Skin.danger, CircleShape))
                Text(
                    when {
                        live -> clock(elapsed)
                        recording != null && (playing || at > 0f) -> clock((at * recording.millis).toLong())
                        recording != null -> clock(recording.millis)
                        else -> "0:00"
                    },
                    style = MaterialTheme.typography.headlineMedium,
                    color = if (live) Skin.danger else Skin.text,
                )
                Text(
                    "/ " + clock(if (!live && recording != null) recording.millis else LONGEST_MS),
                    color = Skin.muted, style = MaterialTheme.typography.titleMedium,
                )
            }
        }
        // The one big button: record, stop, play.
        Box(Modifier.size(124.dp), contentAlignment = Alignment.Center) {
            if (live) Box(
                Modifier.size(84.dp).graphicsLayer { scaleX = 1f + 0.45f * pulse; scaleY = 1f + 0.45f * pulse; alpha = 0.4f * (1f - pulse) }
                    .background(Skin.danger, CircleShape),
            )
            when {
                live -> RoundPress(Glyph.stop, "Stop recording", 84.dp, fill = Skin.danger, tint = Color.White) { finish() }
                recording != null -> RoundPress(
                    if (playing) Glyph.pause else Glyph.play, if (playing) "Pause" else "Listen to your recording", 84.dp, enabled = enabled,
                ) { listen(recording) }
                else -> RoundPress(Glyph.mic, "Record a voice note", 84.dp, solid = false, enabled = enabled) {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) record()
                    else ask.launch(Manifest.permission.RECORD_AUDIO)
                }
            }
        }
        if (recording != null && !live) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedButton(enabled = enabled, onClick = { recording.file.delete(); record() }) {
                Icon(Glyph.again, Skin.text, 16.dp)
                Text("Record again", Modifier.padding(start = 8.dp))
            }
            OutlinedButton(enabled = enabled, onClick = { hush(); recording.file.delete(); levels.clear(); error = ""; set(null) }) {
                Icon(Glyph.trash, Skin.danger, 16.dp)
                Text("Delete", Modifier.padding(start = 8.dp), color = Skin.danger)
            }
        }
        if (error.isNotEmpty()) Text(error, color = Skin.danger, textAlign = TextAlign.Center)
        if (refused) OutlinedButton(onClick = { context.openAppSettings() }) { Text("Open the phone's settings") }
        Text(
            when {
                live -> "Recording. Tap the square when you're done."
                recording != null -> "Listen back, then post it."
                else -> "Tap the microphone to record, up to five minutes. Nothing is sent until you post."
            },
            color = Skin.muted, style = MaterialTheme.typography.labelMedium, textAlign = TextAlign.Center,
        )
    }
}
