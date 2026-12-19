package app.nevermore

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

/**
 * A video: nothing is fetched until you tap play, unless `start`. In a note
 * (`stream` is null) it starts muted if that's your setting, and only one
 * plays at a time.
 */
@OptIn(UnstableApi::class)
@Composable
fun Video(url: String, start: Boolean = false, label: String = "▶  Play video", stream: Playing? = null, shape: Float = 0f) {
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
        ) { Text(label, color = Skin.text, style = MaterialTheme.typography.titleMedium) }
        return
    }
    val inNote = stream == null
    val me = remember(url) { Any() }
    var muted by remember(url) { mutableStateOf(inNote && Skin.videoMuted) }
    val player = remember(url) {
        ExoPlayer.Builder(context).apply {
            // With your proxy covering everything, video goes through it too.
            Engine.web?.let { setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory(it))) }
        }.build().apply {
            setMediaItem(MediaItem.fromUri(url))
            prepare()
            volume = if (muted) 0f else 1f
            playWhenReady = true
            if (inNote) addListener(object : Player.Listener {
                override fun onIsPlayingChanged(isPlaying: Boolean) { if (isPlaying) nowPlaying = me }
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
        stream?.playing = true
        onDispose { stream?.playing = false; if (nowPlaying === me) nowPlaying = null; player.release() }
    }
    Box {
        AndroidView(
            factory = {
                PlayerView(it).apply {
                    this.player = player
                    setShowNextButton(false)
                    setShowPreviousButton(false)
                    if (stream != null) setFullscreenButtonClickListener { full -> stream.full = full }
                }
            },
            // In the small window there's no room for buttons.
            update = { it.useController = stream?.small != true },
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

/**
 * How a live stream's player is being shown: full screen, or in the small
 * window that stays when you leave the app (picture-in-picture).
 */
class Playing {
    /** Asked for with the player's full-screen button. */
    var full by mutableStateOf(false)
    /** The app is in its small window. */
    var small by mutableStateOf(false)
    var playing by mutableStateOf(false)
    val fills get() = full || small

    companion object {
        /** The stream on screen, if one is: the activity asks it when you leave the app. */
        var current: Playing? = null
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
    Column(
        Modifier.fillMaxWidth().border(1.dp, Skin.line).clickable {
            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(p.url))) }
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
