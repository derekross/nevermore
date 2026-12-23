package app.nevermore

import androidx.compose.foundation.layout.height
import kotlinx.coroutines.delay
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.size
import android.content.Intent
import android.net.Uri
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import coil3.decode.BitmapFactoryDecoder
import coil3.request.ImageRequest
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.PlayerView
import coil3.compose.AsyncImage
import uniffi.nm_mobile.Preview

/** A note's pictures: tap one to see it full screen. */
@Composable
fun Pictures(urls: List<String>, shapes: List<Float> = emptyList()) {
    val context = LocalContext.current
    var viewing by remember { mutableStateOf(-1) }
    for ((i, url) in urls.take(4).withIndex()) {
        // With GIFs set not to play, one shows its first frame until you open it.
        val still = !Skin.autoplayGifs && url.substringBefore('?').substringBefore('#').endsWith(".gif", ignoreCase = true)
        Box {
            AsyncImage(
                if (still) remember(url) {
                    ImageRequest.Builder(context).data(url).decoderFactory(BitmapFactoryDecoder.Factory()).memoryCacheKeyExtra("still", "1").build()
                } else url,
                if (urls.size > 1) "Picture ${i + 1} of ${urls.size.coerceAtMost(4)}" else "Picture",
                // A picture whose size the note states gets its room before it
                // loads: the notes below it don't jump when it arrives. (Never
                // taller than a little over square, as before.)
                (shapes.getOrNull(i)?.takeIf { it > 0f }?.let { Modifier.fillMaxWidth().aspectRatio(it.coerceAtLeast(0.8f)) }
                    ?: Modifier.fillMaxWidth().heightIn(max = 420.dp))
                    .border(1.dp, Skin.line).clickable(onClickLabel = "view it larger") { viewing = i },
                contentScale = if ((shapes.getOrNull(i) ?: 0f) > 0f) ContentScale.Crop else ContentScale.FillWidth,
            )
            if (still) Text("GIF", Modifier.align(Alignment.BottomStart).padding(8.dp).background(Color.Black.copy(alpha = 0.6f)).padding(horizontal = 6.dp, vertical = 2.dp), color = Color.White, style = MaterialTheme.typography.labelSmall)
        }
    }
    if (urls.size > 4) Text("+ ${urls.size - 4} more", Modifier.clickable { viewing = 4 }, color = Skin.link, style = MaterialTheme.typography.labelMedium)
    if (viewing >= 0) Viewer(urls, viewing) { viewing = -1 }
}

/** Pictures full screen: swipe between them, pinch to zoom, tap to leave. */
@Composable
fun Viewer(urls: List<String>, start: Int, close: () -> Unit) {
    val context = LocalContext.current
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        val pager = rememberPagerState(start) { urls.size }
        var zoomed by remember { mutableStateOf(false) }
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            // Zoomed in, dragging moves the picture; zoomed out, it turns the page.
            HorizontalPager(pager, Modifier.fillMaxSize(), userScrollEnabled = !zoomed) { page ->
                var scale by remember { mutableFloatStateOf(1f) }
                var offset by remember { mutableStateOf(Offset.Zero) }
                LaunchedEffect(pager.currentPage) {
                    if (pager.currentPage != page) { scale = 1f; offset = Offset.Zero }
                }
                AsyncImage(
                    urls[page], null,
                    Modifier.fillMaxSize()
                        .pointerInput(Unit) {
                            detectTapGestures(
                                onTap = { close() },
                                onDoubleTap = { scale = if (scale > 1f) 1f else 2.5f; offset = Offset.Zero; zoomed = scale > 1f },
                            )
                        }
                        .pointerInput(Unit) {
                            // Only two fingers, or one while zoomed: a plain swipe is the pager's.
                            awaitPointerEventScope {
                                while (true) {
                                    val event = awaitPointerEvent()
                                    if (event.changes.size >= 2 || scale > 1f) {
                                        val pressed = event.changes.filter { it.pressed }
                                        if (pressed.size >= 2) {
                                            val (a, b) = pressed
                                            val now = (a.position - b.position).getDistance()
                                            val before = (a.previousPosition - b.previousPosition).getDistance()
                                            if (before > 0f) scale = (scale * now / before).coerceIn(1f, 6f)
                                        } else if (pressed.size == 1 && scale > 1f) {
                                            offset += pressed[0].position - pressed[0].previousPosition
                                        }
                                        if (scale == 1f) offset = Offset.Zero
                                        zoomed = scale > 1f
                                        event.changes.forEach { it.consume() }
                                    }
                                }
                            }
                        }
                        .graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y },
                    contentScale = ContentScale.Fit,
                )
            }
            Row(Modifier.align(Alignment.TopCenter).fillMaxWidth().statusBarsPadding().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = close) { Text("Close", color = Color.White) }
                Box(Modifier.weight(1f))
                if (urls.size > 1) Text("${pager.currentPage + 1} / ${urls.size}", color = Color.White, style = MaterialTheme.typography.labelLarge)
                TextButton(onClick = { context.copy(urls[pager.currentPage], "Link copied") }) { Text("Copy link", color = Color.White) }
            }
        }
    }
}

/** The one note video allowed to play: starting another pauses it. */
private var nowPlaying by mutableStateOf<Any?>(null)

/** Pause the note video that is playing, if one is. (Songs and voice notes carry on: they're for listening.) */
fun hushVideo() { Playing.current?.player?.pause() }

/**
 * A video: nothing is fetched until you tap play, unless `start`, or
 * `preview`, which shows its first frame until then. In a note
 * (`stream` is null) it starts muted if that's your setting, and only one
 * plays at a time.
 */
@OptIn(UnstableApi::class)
@Composable
fun Video(url: String, start: Boolean = false, label: String = "▶  Play video", stream: Playing? = null, shape: Float = 0f, preview: Boolean = false) {
    val context = LocalContext.current
    var playing by remember(url) { mutableStateOf(start) }
    val fill = stream?.fills == true
    // The video's own shape: what the note says it is, then what the video
    // itself turns out to be. A vertical one gets a tall box and fills it,
    // where a fixed wide box showed it small between two black bars. (No
    // taller than twice its width, so it still fits a screen.)
    var known by remember(url) { mutableStateOf(shape) }
    val box = (if (known > 0f) known else 16f / 9f).coerceIn(0.5f, 3f)
    if (!playing) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(box).background(Skin.raised).border(1.dp, Skin.line).clickable { playing = true },
            contentAlignment = Alignment.Center,
        ) {
            var drawn by remember(url) { mutableStateOf(false) }
            val frame = remember(url, preview) { if (preview) FirstFrame.of(url) else null }
            if (frame != null) AsyncImage(
                frame, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit,
                onSuccess = {
                    drawn = true
                    // The note didn't say what shape it is: the frame does.
                    if (known <= 0f && it.result.image.height > 0) known = it.result.image.width.toFloat() / it.result.image.height
                },
            )
            // Over a picture the words need a dark patch to be readable.
            Text(
                label,
                if (drawn) Modifier.background(Color.Black.copy(alpha = 0.6f)).padding(horizontal = 12.dp, vertical = 6.dp) else Modifier,
                color = if (drawn) Color.White else Skin.text, style = MaterialTheme.typography.titleMedium,
            )
        }
        return
    }
    val inNote = stream == null
    val me = remember(url) { Any() }
    var muted by remember(url) { mutableStateOf(inNote && Skin.videoMuted) }
    // What the small window (picture-in-picture) is told about this video.
    val shown = remember(url) { stream ?: Playing() }
    val player = remember(url) {
        ExoPlayer.Builder(context).apply {
            // With your proxy covering everything, video goes through it too.
            Engine.web?.let { setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory(it))) }
        }.build().apply {
            setMediaItem(MediaItem.fromUri(url))
            prepare()
            volume = if (muted) 0f else 1f
            playWhenReady = true
            addListener(object : Player.Listener {
                // Playing, or about to: not paused, finished or failed.
                override fun onEvents(player: Player, events: Player.Events) {
                    shown.playing = player.playWhenReady && (player.playbackState == Player.STATE_READY || player.playbackState == Player.STATE_BUFFERING)
                }
                override fun onVideoSizeChanged(size: androidx.media3.common.VideoSize) {
                    if (size.width > 0 && size.height > 0) shown.shape = size.width * size.pixelWidthHeightRatio / size.height
                }
            })
            if (inNote) addListener(object : Player.Listener {
                override fun onIsPlayingChanged(isPlaying: Boolean) { if (isPlaying) { nowPlaying = me; Playing.current = shown } }
                override fun onVideoSizeChanged(size: androidx.media3.common.VideoSize) {
                    // (As displayed: a phone's upright video is often stored on its side.)
                    if (size.width > 0 && size.height > 0) known = size.width * size.pixelWidthHeightRatio / size.height
                }
            })
        }
    }
    // Another video started: this one waits.
    if (inNote) LaunchedEffect(nowPlaying) { if (nowPlaying != null && nowPlaying !== me) player.pause() }
    // Left the app: a video in a note stops (a stream carries on in its small window).
    if (inNote) {
        val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
        DisposableEffect(owner, player) {
            val watch = androidx.lifecycle.LifecycleEventObserver { _, event ->
                if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) player.pause()
            }
            owner.lifecycle.addObserver(watch)
            onDispose { owner.lifecycle.removeObserver(watch) }
        }
    }
    // Scrolled away or closed: the player lets go of the network and the decoder.
    DisposableEffect(url) {
        if (inNote) shown.player = player
        onDispose {
            shown.playing = false
            shown.player = null
            if (inNote && Playing.current === shown) Playing.current = null
            if (nowPlaying === me) nowPlaying = null
            player.release()
        }
    }
    Box {
        AndroidView(
            factory = {
                (if (inNote) notePlayer(it) else PlayerView(it)).apply {
                    this.player = player
                    setShowNextButton(false)
                    setShowPreviousButton(false)
                    if (stream != null) setFullscreenButtonClickListener { full -> stream.full = full }
                }
            },
            // In the small window there's no room for buttons.
            update = {
                it.useController = !shown.small
                // The small window has a picture of its own (InSmallWindow); this one takes it back after.
                if (inNote) it.player = if (shown.small) null else player
            },
            modifier = (if (fill) Modifier.fillMaxSize() else Modifier.fillMaxWidth().aspectRatio(box)).background(Color.Black),
        )
        // Sound on or off; your choice is how the next video starts.
        if (inNote) Text(
            if (muted) "Unmute" else "Mute",
            Modifier.align(Alignment.TopEnd).padding(8.dp).background(Color.Black.copy(alpha = 0.6f)).clickable {
                muted = !muted
                player.volume = if (muted) 0f else 1f
                Skin.muteVideos(context, muted)
            }.padding(horizontal = 10.dp, vertical = 6.dp),
            color = Color.White, style = MaterialTheme.typography.labelMedium,
        )
    }
}

private fun notePlayer(context: android.content.Context) = android.view.LayoutInflater.from(context).inflate(R.layout.note_player, null) as PlayerView

/**
 * How a video or live stream is being shown: full screen (streams), or in
 * the small window that stays when you leave the app (picture-in-picture).
 */
class Playing {
    /** Asked for with the player's full-screen button. */
    var full by mutableStateOf(false)
    /** The app is in its small window. */
    var small by mutableStateOf(false)
    /** It is playing now, not just open: only then does leaving the app make a small window. */
    var playing by mutableStateOf(false)
    /** Width / height, once known. */
    var shape by mutableFloatStateOf(16f / 9f)
    /** A note's video, for the small window to show on its own (a stream's page does that itself). */
    var player by mutableStateOf<Player?>(null)
    /** The small window's shape. (Android refuses anything narrower or wider than about 1 : 2.39.) */
    val ratio get() = android.util.Rational((shape.coerceIn(0.42f, 2.38f) * 1000).toInt(), 1000)
    val fills get() = full || small

    companion object {
        /** The stream on screen, or the note video that played last: the activity asks it when you leave the app. */
        var current by mutableStateOf<Playing?>(null)
    }
}

/**
 * The app, or in the small window only the note video that is playing. The
 * app keeps its full size underneath: made small, its lists would drop the
 * very note whose video is playing.
 */
@OptIn(UnstableApi::class)
@Composable
fun InSmallWindow(now: Playing?, app: @Composable () -> Unit) {
    val player = now?.player.takeIf { now?.small == true }
    val size = remember { intArrayOf(0, 0) }
    Box(Modifier.fillMaxSize()) {
        Box(
            Modifier.layout { it, room ->
                if (player == null || size[0] == 0) { size[0] = room.maxWidth; size[1] = room.maxHeight }
                val placed = it.measure(Constraints.fixed(size[0], size[1]))
                layout(room.maxWidth, room.maxHeight) { placed.place(0, 0) }
            },
        ) { app() }
        if (player != null) AndroidView(
            factory = { notePlayer(it).apply { useController = false } },
            update = { it.player = player },
            onRelease = { it.player = null },
            modifier = Modifier.fillMaxSize().background(Color.Black),
        )
    }
}

/** What a link points at: its title, site and picture. Tap to open it. */
@Composable
fun LinkCard(url: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    var preview by remember(url) { mutableStateOf(session.previews[url]) }
    LaunchedEffect(url) {
        if (!session.previews.containsKey(url)) {
            // Remembered either way, so a page with nothing to show isn't asked again.
            session.previews[url] = runCatching { session.core.linkPreview(url) }.getOrNull()
            preview = session.previews[url]
        }
    }
    val p: Preview = preview ?: return
    if (p.title.isEmpty() && p.image.isEmpty()) return
    if (p.audio.isNotEmpty()) return SongCard(p)
    Column(
        Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable {
            // A live stream opens here; other pages in the browser.
            if (!session.openLink(url)) runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(p.url))) }
        },
    ) {
        if (p.image.isNotEmpty()) AsyncImage(p.image, null, Modifier.fillMaxWidth().heightIn(max = 220.dp), contentScale = ContentScale.Crop)
        Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            if (p.site.isNotEmpty()) Text(p.site, color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 1)
            if (p.title.isNotEmpty()) Text(p.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (p.description.isNotEmpty()) Text(p.description, color = Skin.muted, style = MaterialTheme.typography.bodySmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun clock(ms: Long): String {
    val s = ms / 1000
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s % 3600 / 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

/**
 * A song, an episode or an album from Wavlake, Fountain or OnlyBoosts: its cover, a play
 * button and where it has got to. An album plays through its tracks. Nothing is fetched until you press play, and
 * only one thing plays at a time. Its title opens it where it came from.
 */
@OptIn(UnstableApi::class)
@Composable
private fun SongCard(p: Preview) {
    val context = LocalContext.current
    val me = remember(p.audio) { Any() }
    var player by remember(p.audio) { mutableStateOf<ExoPlayer?>(null) }
    var playing by remember(p.audio) { mutableStateOf(false) }
    var waiting by remember(p.audio) { mutableStateOf(false) }
    var failed by remember(p.audio) { mutableStateOf(false) }
    var at by remember(p.audio) { mutableStateOf(0L) }
    var length by remember(p.audio) { mutableStateOf(0L) }
    var track by remember(p.audio) { mutableStateOf(0) }
    val toggle = {
        val now = player
        if (now == null) {
            failed = false
            player = ExoPlayer.Builder(context).apply {
                // With your proxy covering everything, audio goes through it too.
                Engine.web?.let { setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory(it))) }
            }.build().apply {
                setMediaItems(p.tracks.map { it.audio }.ifEmpty { listOf(p.audio) }.map(MediaItem::fromUri), track, 0L)
                addListener(object : Player.Listener {
                    override fun onIsPlayingChanged(isPlaying: Boolean) { playing = isPlaying; if (isPlaying) nowPlaying = me }
                    override fun onPlaybackStateChanged(state: Int) {
                        waiting = state == Player.STATE_BUFFERING
                        // At the end: back to the start, ready to play again.
                        if (state == Player.STATE_ENDED) { pause(); seekTo(0, 0L) }
                    }
                    override fun onMediaItemTransition(item: MediaItem?, reason: Int) { track = currentMediaItemIndex; at = 0; length = 0 }
                    override fun onPlayerError(error: androidx.media3.common.PlaybackException) { failed = true }
                })
                prepare()
                playWhenReady = true
            }
        } else if (now.isPlaying) now.pause() else { failed = false; if (now.playerError != null) now.prepare(); now.play() }
    }
    // Something else started: this one waits.
    LaunchedEffect(nowPlaying) { if (nowPlaying != null && nowPlaying !== me) player?.pause() }
    // Where it has got to, while it plays.
    LaunchedEffect(player, playing) {
        while (true) {
            player?.let { at = it.currentPosition; length = it.duration.takeIf { d -> d > 0 } ?: 0L }
            if (!playing) break
            delay(500)
        }
    }
    // Left the app, or the note scrolled away: it stops and lets go.
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(owner, p.audio) {
        val watch = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) player?.pause()
        }
        owner.lifecycle.addObserver(watch)
        onDispose {
            owner.lifecycle.removeObserver(watch)
            if (nowPlaying === me) nowPlaying = null
            player?.release()
            player = null
        }
    }
    Row(
        Modifier.fillMaxWidth().border(1.dp, Skin.line).padding(10.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(84.dp).background(Skin.raised)
                .clickable(onClickLabel = if (playing) "pause" else "play", role = androidx.compose.ui.semantics.Role.Button, onClick = toggle)
                .semantics { contentDescription = (if (playing) "Pause " else "Play ") + p.title },
            contentAlignment = Alignment.Center,
        ) {
            if (p.image.isNotEmpty()) AsyncImage(p.image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            Box(Modifier.size(44.dp).background(Color.Black.copy(alpha = 0.65f), androidx.compose.foundation.shape.CircleShape), contentAlignment = Alignment.Center) {
                Text(if (waiting) "…" else if (playing) "❚❚" else "▶", color = Color.White, style = MaterialTheme.typography.titleMedium)
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Column(
                Modifier.fillMaxWidth().clickable(onClickLabel = "open it") {
                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(p.url))) }
                },
            ) {
                if (p.site.isNotEmpty()) Text(p.site + "  ↗", color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(p.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (failed) Text("This didn't play. Tap its title to open it there.", color = Skin.danger, style = MaterialTheme.typography.labelSmall)
            if (player != null && !failed) {
                androidx.compose.material3.Slider(
                    value = if (length > 0) (at.toFloat() / length).coerceIn(0f, 1f) else 0f,
                    onValueChange = { to -> if (length > 0) { at = (to * length).toLong(); player?.seekTo(at) } },
                    enabled = length > 0,
                    modifier = Modifier.fillMaxWidth().height(28.dp).semantics { contentDescription = "Position in the song" },
                )
                Text(clock(at) + if (length > 0) " / " + clock(length) else "", color = Skin.muted, style = MaterialTheme.typography.labelSmall)
            }
            // An album: which track, and the ones either side.
            if (p.tracks.size > 1) Row(verticalAlignment = Alignment.CenterVertically) {
                val go = { to: Int -> track = to; player?.let { failed = false; it.seekTo(to, 0L); if (it.playerError != null) it.prepare(); it.play() } ?: toggle() }
                @Composable
                fun step(mark: String, label: String, to: Int) = Box(
                    Modifier.size(40.dp).clickable(enabled = to in p.tracks.indices, onClickLabel = label, role = androidx.compose.ui.semantics.Role.Button) { go(to) }
                        .semantics { contentDescription = label },
                    contentAlignment = Alignment.Center,
                ) { Text(mark, color = if (to in p.tracks.indices) Skin.link else Skin.line, style = MaterialTheme.typography.titleMedium) }
                step("‹", "Previous track", track - 1)
                Text(
                    "${track + 1} of ${p.tracks.size}  ·  ${p.tracks[track].title}", Modifier.weight(1f),
                    color = Skin.muted, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                step("›", "Next track", track + 1)
            }
        }
    }
}

/**
 * A voice note: a play button, its sound drawn as bars that light as it
 * plays (tap them to jump), and how long it is. Nothing is fetched until
 * you press play, and only one thing plays at a time.
 */
@OptIn(UnstableApi::class)
@Composable
fun VoiceCard(url: String, wave: List<Int>, secs: Long) {
    val context = LocalContext.current
    val bars = remember(wave) { if (wave.isEmpty()) List(40) { 30 } else wave }
    val me = remember(url) { Any() }
    var player by remember(url) { mutableStateOf<ExoPlayer?>(null) }
    var playing by remember(url) { mutableStateOf(false) }
    var waiting by remember(url) { mutableStateOf(false) }
    var failed by remember(url) { mutableStateOf(false) }
    var at by remember(url) { mutableStateOf(0L) }
    var length by remember(url) { mutableStateOf(secs * 1000) }
    val toggle = {
        val now = player
        if (now == null) {
            failed = false
            waiting = true
            player = ExoPlayer.Builder(context).apply {
                // With your proxy covering everything, audio goes through it too.
                Engine.web?.let { setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory(it))) }
            }.build().apply {
                setAudioAttributes(
                    androidx.media3.common.AudioAttributes.Builder().setUsage(androidx.media3.common.C.USAGE_MEDIA)
                        .setContentType(androidx.media3.common.C.AUDIO_CONTENT_TYPE_SPEECH).build(),
                    true,
                )
                setMediaItem(MediaItem.fromUri(url))
                addListener(object : Player.Listener {
                    override fun onIsPlayingChanged(isPlaying: Boolean) { playing = isPlaying; if (isPlaying) nowPlaying = me }
                    override fun onPlaybackStateChanged(state: Int) {
                        waiting = state == Player.STATE_BUFFERING
                        // At the end: back to the start, ready to play again.
                        if (state == Player.STATE_ENDED) { pause(); seekTo(0); at = 0 }
                    }
                    override fun onPlayerError(error: androidx.media3.common.PlaybackException) { failed = true; waiting = false }
                })
                prepare()
                playWhenReady = true
            }
        } else if (now.isPlaying) now.pause() else { failed = false; if (now.playerError != null) now.prepare(); now.play() }
    }
    // Something else started: this one waits.
    LaunchedEffect(nowPlaying) { if (nowPlaying != null && nowPlaying !== me) player?.pause() }
    // Where it has got to, while it plays.
    LaunchedEffect(player, playing) {
        while (true) {
            player?.let { at = it.currentPosition; it.duration.takeIf { d -> d > 0 }?.let { d -> length = d } }
            if (!playing) break
            delay(60)
        }
    }
    // Left the app, or the note scrolled away: it stops and lets go.
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    DisposableEffect(owner, url) {
        val watch = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) player?.pause()
        }
        owner.lifecycle.addObserver(watch)
        onDispose {
            owner.lifecycle.removeObserver(watch)
            if (nowPlaying === me) nowPlaying = null
            player?.release()
            player = null
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundPress(
                if (waiting) Glyph.more else if (playing) Glyph.pause else Glyph.play,
                if (playing) "Pause voice note" else "Play voice note", 44.dp, solid = !waiting, onClick = toggle,
            )
            Waveform(
                bars, if (length > 0) (at.toFloat() / length).coerceIn(0f, 1f) else 0f,
                Modifier.weight(1f).height(40.dp).semantics { contentDescription = "Voice note. Tap to jump to a place in it." },
                onSeek = if (player != null && length > 0) ({ to -> at = (to * length).toLong(); player?.seekTo(at) }) else null,
            )
            Text(clock(if (at > 0 || playing) at else length), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
        }
        if (failed) Text("This voice note didn't play. Its file may be gone from the server.", color = Skin.danger, style = MaterialTheme.typography.labelSmall)
    }
}

/** A Lightning invoice in a note: what it asks for, and a way to pay it. */
@Composable
fun InvoiceCard(invoice: String) {
    val session = LocalSession.current
    val context = LocalContext.current
    val bill = remember(invoice) { session.core.readInvoice(invoice) } ?: return
    Column(Modifier.fillMaxWidth().border(1.dp, Skin.line).padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            "⚡ " + (bill.sats?.let { "$it sats" } ?: "Lightning invoice, any amount") + if (bill.expired) " · expired" else "",
            style = MaterialTheme.typography.titleSmall, color = if (bill.expired) Skin.muted else Skin.text,
        )
        if (bill.description.isNotEmpty()) Text(bill.description, color = Skin.muted, style = MaterialTheme.typography.bodySmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            // Paying is your wallet app's job: this hands the invoice to it.
            if (!bill.expired) TextButton(onClick = {
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("lightning:${bill.invoice}"))) }
                    .onFailure { context.say("No wallet app on this phone opens Lightning invoices") }
            }) { Text("Pay with a wallet app") }
            TextButton(onClick = { context.copy(bill.invoice, "Invoice copied") }) { Text("Copy") }
        }
    }
}
