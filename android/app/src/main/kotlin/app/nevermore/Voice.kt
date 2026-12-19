package app.nevermore

import android.Manifest
import android.content.pm.PackageManager
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.Build
import android.os.SystemClock
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay
import java.io.File

/** A finished voice recording (m4a, in the app's private cache). */
class Recording(val file: File, val millis: Long)

/** The longest voice note (the core refuses longer than ten minutes). */
private const val LONGEST_MS = 5 * 60 * 1000L

private fun clock(ms: Long) = "${ms / 60000}:${"%02d".format(ms / 1000 % 60)}"

/** Record a voice note, listen back, record again. */
@Composable
fun VoiceTab(modifier: Modifier, enabled: Boolean, recording: Recording?, set: (Recording?) -> Unit) {
    val context = LocalContext.current
    var recorder by remember { mutableStateOf<MediaRecorder?>(null) }
    var player by remember { mutableStateOf<MediaPlayer?>(null) }
    var began by remember { mutableLongStateOf(0L) }
    var elapsed by remember { mutableLongStateOf(0L) }
    var error by remember { mutableStateOf("") }
    val file = remember { File(context.cacheDir, "voice-${System.currentTimeMillis()}.m4a") }

    val stop = {
        recorder?.let { r ->
            val ms = SystemClock.elapsedRealtime() - began
            // Stopping right after starting throws: nothing was recorded.
            val ok = runCatching { r.stop() }.isSuccess
            r.release()
            recorder = null
            if (ok && ms > 500) set(Recording(file, ms)) else { file.delete(); error = "That was too short to keep." }
        }
    }
    val start = {
        error = ""
        player?.release()
        player = null
        set(null)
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
            error = "Couldn't start recording."
        }
    }
    var refused by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) start() else { error = "Nevermore needs the microphone to record a voice note. Allow it in the phone's settings for this app."; refused = true }
    }
    // The clock, and the limit.
    LaunchedEffect(recorder) {
        while (recorder != null) {
            elapsed = SystemClock.elapsedRealtime() - began
            if (elapsed >= LONGEST_MS) stop()
            delay(200)
        }
    }
    // Leaving the composer mid-recording lets go of the microphone.
    DisposableEffect(Unit) {
        onDispose {
            recorder?.let { runCatching { it.stop() }; it.release() }
            player?.release()
        }
    }

    Column(modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            when {
                recorder != null -> clock(elapsed)
                recording != null -> clock(recording.millis)
                else -> "0:00"
            },
            style = MaterialTheme.typography.displaySmall,
            color = if (recorder != null) Skin.danger else Skin.text,
        )
        if (error.isNotEmpty()) Text(error, color = Skin.danger)
        if (refused) OutlinedButton(onClick = { context.openAppSettings() }) { Text("Open the phone's settings") }
        when {
            recorder != null -> Button(onClick = { stop() }) { Text("Stop") }
            recording != null -> Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedButton(enabled = enabled, onClick = {
                    if (player != null) {
                        player?.release()
                        player = null
                    } else {
                        player = runCatching {
                            MediaPlayer().apply {
                                setDataSource(recording.file.absolutePath)
                                setOnCompletionListener { it.release(); player = null }
                                prepare()
                                start()
                            }
                        }.getOrNull()
                    }
                }) { Text(if (player != null) "Stop listening" else "Listen") }
                OutlinedButton(enabled = enabled, onClick = { recording.file.delete(); start() }) { Text("Record again") }
            }
            else -> Button(enabled = enabled, onClick = {
                if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) start()
                else ask.launch(Manifest.permission.RECORD_AUDIO)
            }) { Text("Record") }
        }
        Text(
            if (recording != null) "Listen back, then post it." else "Up to five minutes. Nothing is sent until you post.",
            color = Skin.muted, style = MaterialTheme.typography.labelMedium,
        )
    }
}
