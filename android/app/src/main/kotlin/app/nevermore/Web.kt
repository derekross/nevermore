package app.nevermore

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseOutCubic
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.allowHardware
import coil3.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import uniffi.nm_mobile.Draft
import uniffi.nm_mobile.Trustr
import java.io.File
import java.text.DateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

// Your web of trust: you in the middle, the people you follow around you,
// the people they follow around them, everyone else TrustR ranked further
// out. Who is drawn and where comes from the core, the same as on the
// desktop; turning, zooming and drawing are here.

private class Star(
    val pubkey: String, val name: String, val picture: String, val trusted: Boolean, val ring: Int, val score: Int,
    val followedBy: Int, val flagged: Boolean, val x: Float, val y: Float, val z: Float, val glow: Float,
    /** Where it glides from. */
    val fx: Float = x, val fy: Float = y, val fz: Float = z, val isNew: Boolean = false,
)

private class Sky(
    val ready: Boolean = false, val name: String = "", val picture: String = "", val rings: List<Int> = listOf(0, 0, 0),
    val flagged: Int = 0, val rankedAt: Long = 0, val stars: List<Star> = emptyList(),
) {
    val radii get() = if (rings[2] > 0) listOf(0.35f, 0.675f, 0.97f) else listOf(0.35f, 0.675f)
}

/** `before`: the picture on screen now, which everyone glides from. */
private fun readSky(json: String, before: Sky): Sky {
    val o = JSONObject(json)
    if (!o.optBoolean("ready")) return Sky()
    val old = before.stars.associateBy { it.pubkey }
    val list = o.getJSONArray("stars")
    val stars = (0 until list.length()).map { i ->
        val s = list.getJSONObject(i)
        val key = s.getString("pubkey")
        val was = old[key]
        val (x, y, z) = listOf("x", "y", "z").map { s.getDouble(it).toFloat() }
        Star(
            key, s.optString("name"), s.optString("picture"), s.optBoolean("trusted"), s.getInt("ring"), s.getInt("score"),
            s.getInt("followedBy"), s.getBoolean("flagged"), x, y, z, s.getDouble("glow").toFloat(),
            was?.x ?: x, was?.y ?: y, was?.z ?: z, was == null,
        )
    }
    val me = o.getJSONObject("me")
    val rings = o.getJSONArray("rings")
    return Sky(true, me.optString("name"), me.optString("picture"), List(3) { rings.getInt(it) }, o.getInt("flagged"), o.optLong("rankedAt"), stars)
}

/** Someone picked: who you follow that follows them. */
private class Standing(val pubkey: String, val ring: Int, val muted: Boolean, val flaggedBy: Int, val followers: Set<String>, val names: List<String>)

private fun JSONArray.strings() = (0 until length()).map { getString(it) }

private fun readStanding(json: String) = JSONObject(json).let {
    Standing(it.getString("pubkey"), it.getInt("ring"), it.getBoolean("muted"), it.getInt("flaggedBy"), it.getJSONArray("followers").strings().toSet(), it.getJSONArray("names").strings())
}

/** Someone the last refresh changed. -1: not ranked. */
private class Changed(val pubkey: String, val name: String, val picture: String, val trusted: Boolean, val was: Int, val score: Int) {
    val about get() = if (was < 0) "Score $score" else if (score < 0) "Score was $was" else "Score $was → $score"
}

/** What the last refresh changed: a heading and its people, three times at most. */
private class Changes(val before: Long, val groups: List<Pair<String, List<Changed>>>)

/** null: there's nothing to compare yet. */
private fun readChanges(json: String): Changes? {
    if (json == "null") return null
    val o = JSONObject(json)
    val lists = o.getJSONArray("lists")
    val moved = o.getInt("moved")
    val heads = listOf(o.getInt("joined") to "joined", o.getInt("left") to "left", moved to if (moved == 1) "score changed" else "scores changed")
    return Changes(
        o.getLong("before"),
        heads.mapIndexedNotNull { i, (n, what) ->
            val l = lists.getJSONArray(i)
            if (n == 0) null else "${count(n)} $what" to List(l.length()) { j ->
                l.getJSONObject(j).run { Changed(getString("pubkey"), getString("name"), optString("picture"), optBoolean("trusted"), getInt("was"), getInt("score")) }
            }
        },
    )
}

private fun count(n: Int) = String.format(Locale.getDefault(), "%,d", n)

private fun about(s: Star) = (if (s.score >= 0) "Score ${s.score}  ·  " else "") + when {
    s.flagged -> "Muted or reported"
    s.ring == 1 -> "You follow them"
    s.ring == 2 -> "Followed by people you follow"
    else -> "Further out"
}

private fun about(s: Standing): String {
    val n = s.followers.size
    val you = if (s.ring == 1) "You follow them. " else ""
    if (n == 0) return you + if (s.ring == 1) "Nobody else you follow does." else "Nobody you follow follows them."
    val named = s.names.take(3)
    val rest = n - named.size
    return you + "Followed by " + when {
        rest > 0 -> named.joinToString(", ") + " and ${count(rest)} ${if (rest == 1) "other" else "others"} you follow."
        named.size > 1 -> named.dropLast(1).joinToString(", ") + " and ${named.last()}."
        else -> named.first() + "."
    }
}

/** Where a place in the web falls on the screen. */
private class Eye(yaw: Float, pitch: Float, val centre: Offset, val reach: Float) {
    private val cy = cos(yaw)
    private val sy = sin(yaw)
    private val cp = cos(pitch)
    private val sp = sin(pitch)

    fun near(x: Float, y: Float, z: Float) = 3.2f / (3.2f + (x * sy + z * cy) * cp - y * sp)
    fun at(x: Float, y: Float, z: Float): Offset {
        val n = near(x, y, z)
        return Offset(centre.x + (x * cy - z * sy) * reach * n, centre.y - (y * cp + (x * sy + z * cy) * sp) * reach * n)
    }
}

/** One star as it's drawn. */
private class Spot(val star: Star, val at: Offset, val size: Float, val near: Float)

private fun spots(stars: List<Star>, eye: Eye, t: Float, dots: Float) = stars.map { s ->
    val x = s.fx + (s.x - s.fx) * t
    val y = s.fy + (s.y - s.fy) * t
    val z = s.fz + (s.z - s.fz) * t
    val near = eye.near(x, y, z)
    Spot(s, eye.at(x, y, z), (2f + 5.5f * s.glow * s.glow) * near * dots, near)
}

private fun DrawScope.web(spots: List<Spot>, eye: Eye, rings: List<Float>, line: Float, t: Float = 1f, picked: String = "", standing: Standing? = null) {
    for (r in rings) {
        val path = Path()
        for (i in 0..90) {
            val a = i / 90f * 2 * PI.toFloat()
            val p = eye.at(r * cos(a), 0f, r * sin(a))
            if (i == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
        }
        drawPath(path, Skin.muted.copy(alpha = 0.22f), style = Stroke(line))
    }
    // Someone picked: lines to the people you follow who follow them, and
    // from those to you.
    val chosen = spots.firstOrNull { it.star.pubkey == picked }
    val linked = if (chosen != null && standing?.pubkey == picked) standing.followers else emptySet()
    if (chosen != null) {
        for (s in spots) if (s.star.pubkey in linked) {
            drawLine(Skin.accent.copy(alpha = 0.5f), chosen.at, s.at, line)
            drawLine(Skin.accent.copy(alpha = 0.2f), s.at, eye.centre, line)
        }
        if (chosen.star.ring == 1) drawLine(Skin.accent.copy(alpha = 0.9f), chosen.at, eye.centre, line)
    }
    // The furthest first, so the nearer ones are on top.
    for (s in spots.sortedBy { it.near }) {
        val star = s.star
        var alpha = (0.45f + 0.55f * star.glow) * ((s.near - 0.45f) * 1.7f).coerceIn(0.5f, 1f)
        if (star.isNew) alpha *= t
        if (chosen != null) alpha = if (s === chosen || star.pubkey in linked) 1f else alpha * 0.3f
        val colour = if (star.flagged) Skin.danger else when (star.ring) { 1 -> Skin.link; 2 -> Skin.text; else -> Skin.muted }
        if (star.glow > 0.6f || s === chosen) drawCircle(colour, s.size * 2.6f, s.at, alpha * 0.13f)
        drawCircle(colour, s.size, s.at, alpha)
        if (s === chosen) drawCircle(Skin.text, s.size + 4 * line, s.at, style = Stroke(line * 1.5f))
    }
}

private fun webPrefs(context: Context) = context.getSharedPreferences("look", Context.MODE_PRIVATE)

@Composable
fun WebScreen() {
    val session = LocalSession.current
    val context = LocalContext.current
    val density = LocalDensity.current.density
    var sky by remember { mutableStateOf(Sky()) }
    var trustr by remember { mutableStateOf<Trustr?>(null) }
    var picked by remember { mutableStateOf("") }
    var standing by remember { mutableStateOf<Standing?>(null) }
    var listed by remember { mutableStateOf(false) }
    var changes by remember { mutableStateOf<Changes?>(null) }
    var comparing by remember { mutableStateOf(false) }
    var sharing by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    var yaw by remember { mutableFloatStateOf(0.4f) }
    var pitch by remember { mutableFloatStateOf(0.8f) }
    var zoom by remember { mutableFloatStateOf(1f) }
    val glide = remember { Animatable(1f) }
    val still = remember { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    var spin by remember { mutableStateOf(webPrefs(context).getBoolean("webSpin", true)) }

    // What's drawn, kept current: at once when a ranking arrives or someone
    // is picked, and now and then for names and follow lists still coming in.
    WhileShown(picked) {
        var shown = ""
        var since = 0
        while (true) {
            val now = session.core.trustr()
            val changed = now.at != trustr?.at || now.on != trustr?.on
            trustr = now
            if (changed || !sky.ready || since >= 20 || shown.isEmpty()) {
                since = 0
                val json = session.core.webOfTrust(picked)
                if (json != shown) {
                    val next = withContext(Dispatchers.Default) { runCatching { readSky(json, sky) }.getOrNull() }
                    if (next != null) {
                        val moves = sky.ready && next.stars.any { it.isNew || it.x != it.fx || it.y != it.fy || it.z != it.fz }
                        glide.snapTo(if (moves) 0f else 1f)
                        sky = next
                        shown = json
                        if (moves) launch { glide.animateTo(1f, tween(1400, easing = EaseOutCubic)) }
                    }
                }
            }
            delay(2000)
            since += 2
        }
    }
    // Again when it opens: names may have arrived since.
    LaunchedEffect(trustr?.at, trustr?.on, comparing) {
        if (trustr?.on != true) { changes = null; comparing = false; return@LaunchedEffect }
        val json = session.core.webChanges()
        changes = withContext(Dispatchers.Default) { runCatching { readChanges(json) }.getOrNull() }
        if (changes == null) comparing = false
    }
    LaunchedEffect(picked) {
        standing = null
        if (picked.isNotEmpty()) standing = runCatching { readStanding(session.core.webStanding(picked)) }.getOrNull()
    }
    val turning = spin && !still && picked.isEmpty() && !listed && !comparing && !sharing && !asking
    WhileShown(turning) {
        var last = 0L
        while (turning) withFrameNanos { now ->
            if (last > 0) yaw += min((now - last) / 1e9f, 0.1f) * 0.06f
            last = now
        }
    }
    BackHandler(picked.isNotEmpty() || listed || comparing) { if (picked.isNotEmpty()) picked = "" else { listed = false; comparing = false } }

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BackButton(onClick = { session.back() })
            Text("Your web of trust", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            TextButton(onClick = {
                val picture = listed || comparing
                listed = !picture; comparing = false; picked = ""
            }) { Text(if (listed || comparing) "Picture" else "List") }
            TextButton(enabled = sky.ready && sky.stars.isNotEmpty(), onClick = { sharing = true }) { Text("Share") }
        }
        HorizontalDivider()
        if (listed) {
            WebList(sky) { picked = it; listed = false }
            return@Column
        }
        val compared = changes
        if (comparing && compared != null) {
            WebChanges(compared) {
                // Someone who left may not be in the picture at all.
                if (it.score < 0) session.open(Screen.Profile(it.pubkey)) else { picked = it.pubkey; comparing = false }
            }
            return@Column
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().clipToBounds()) {
            val w = constraints.maxWidth.toFloat()
            val h = constraints.maxHeight.toFloat()
            val centre = Offset(w / 2, h * 0.47f)
            val reach = min(w * 0.46f, h * 0.56f) * (if (sky.rings[2] > 0) 1f else 1.3f) * zoom
            val dots = density * 0.6f * sqrt(zoom)
            // The latest of each, for the finger's code below.
            val eye = Eye(yaw, pitch, centre, reach)
            val find = remember { arrayOf<(Offset) -> String>({ "" }) }
            find[0] = { p ->
                spots(sky.stars, eye, glide.value, dots)
                    .map { it to hypot(it.at.x - p.x, it.at.y - p.y) - it.size }
                    .filter { it.second < 18 * density }.minByOrNull { it.second }?.first?.star?.pubkey ?: ""
            }
            Canvas(
                Modifier.fillMaxSize()
                    .semantics { contentDescription = "Your web of trust, drawn. List shows the same people." }
                    .pointerInput(Unit) { detectTapGestures { picked = find[0](it) } }
                    .pointerInput(Unit) {
                        detectTransformGestures { _, pan, by, _ ->
                            yaw += pan.x / density * 0.007f
                            pitch = (pitch + pan.y / density * 0.006f).coerceIn(-1.4f, 1.4f)
                            zoom = (zoom * by).coerceIn(0.5f, 6f)
                        }
                    },
            ) { web(spots(sky.stars, eye, glide.value, dots), eye, if (sky.ready) sky.radii else emptyList(), density, glide.value, picked, standing) }

            // You.
            if (sky.ready) Box(
                Modifier.offset { IntOffset((centre.x - 21 * density).toInt(), (centre.y - 21 * density).toInt()) }
                    .size(42.dp).background(Skin.bg, CircleShape).border(1.dp, Skin.accent, CircleShape).padding(3.dp).clip(CircleShape).background(Skin.raised),
                contentAlignment = Alignment.Center,
            ) {
                if (sky.picture.isNotEmpty()) AsyncImage(sky.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else Text(sky.name.take(1).uppercase(), color = Skin.muted)
            }

            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                if (sky.ready) for ((colour, n, label) in counts(sky, "you follow") + Triple(Skin.danger, sky.flagged, "muted or reported")) if (n > 0) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Box(Modifier.size(8.dp).background(colour, CircleShape))
                        Text("${count(n)} $label", style = MaterialTheme.typography.bodySmall)
                    }
                }
                if (sky.ready && sky.rings.sum() + sky.flagged > sky.stars.size) Text("Showing ${sky.stars.size} of them.", style = MaterialTheme.typography.labelSmall, color = Skin.muted)
            }
            if (!sky.ready || sky.stars.isEmpty()) Text(
                if (sky.ready) "Follow some people, and they'll appear around you." else "Loading your network…",
                Modifier.align(Alignment.Center).padding(top = 90.dp), color = Skin.muted,
            )
        }
        HorizontalDivider()
        Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            val star = sky.stars.firstOrNull { it.pubkey == picked }
            if (picked.isNotEmpty()) Picked(star, standing, close = { picked = "" }) { session.open(Screen.Profile(picked)) }
            else {
                val t = trustr
                if (t != null) Text(
                    when {
                        t.working -> "${t.step.ifEmpty { "Working" }}…"
                        t.error.isNotEmpty() -> t.error
                        t.on -> "Ranked by TrustR on ${DateFormat.getDateInstance().format(Date(t.at.toLong() * 1000))}."
                        else -> "This is from your own follows. TrustR can rank people beyond them."
                    },
                    color = if (!t.working && t.error.isNotEmpty()) Skin.danger else Skin.muted, style = MaterialTheme.typography.bodySmall,
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (t != null && !t.working && !t.waiting) TextButton(onClick = { asking = true }) { Text(if (t.on) "Refresh now" else "Use TrustR") }
                    if (changes != null) TextButton(onClick = { comparing = true }) { Text("What changed") }
                    if (!still) TextButton(onClick = {
                        spin = !spin
                        webPrefs(context).edit().putBoolean("webSpin", spin).apply()
                    }) { Text(if (spin) "Stop turning" else "Turn slowly") }
                    if (zoom != 1f) TextButton(onClick = { zoom = 1f }) { Text("Reset zoom") }
                }
            }
        }
    }
    if (asking) AskTrustr({ asking = false }) {
        asking = false
        session.scope.launch {
            // What went wrong is in the status.
            try { session.core.askTrustr() } catch (_: Exception) {}
            trustr = session.core.trustr()
        }
    }
    if (sharing) ShareWeb(sky, yaw, pitch, close = { sharing = false }) { uri, text ->
        sharing = false
        session.open(Screen.Write(null, draft = Draft("", text, emptyList(), null, null, null, 0uL), picture = uri))
    }
}

private fun counts(sky: Sky, first: String) = listOf(Triple(Skin.link, sky.rings[0], first), Triple(Skin.text, sky.rings[1], "they follow"), Triple(Skin.muted, sky.rings[2], "further out"))

@Composable
private fun Portrait(star: Star?, size: Int) = Portrait(star?.name ?: "?", star?.picture ?: "", star?.trusted == true, size)

@Composable
private fun Portrait(name: String, picture: String, trusted: Boolean, size: Int) {
    Box(Modifier.size(size.dp).clip(CircleShape).background(Skin.raised), contentAlignment = Alignment.Center) {
        if (picture.isNotEmpty() && (trusted || Skin.strangerMedia)) AsyncImage(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Text(name.take(1).uppercase(), color = Skin.muted)
    }
}

@Composable
private fun Picked(star: Star?, standing: Standing?, close: () -> Unit, open: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Portrait(star, 44)
        Column {
            Text(star?.name ?: "", style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (star != null && star.score >= 0) Text("Score ${star.score}", color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
    Text(if (standing == null) "Looking…" else about(standing), color = Skin.muted, style = MaterialTheme.typography.bodySmall)
    if (standing != null && (standing.muted || standing.flaggedBy > 0)) Text(
        if (standing.muted) "You muted them." else "Muted or reported by ${count(standing.flaggedBy)} ${if (standing.flaggedBy == 1) "person" else "people"} you follow.",
        color = Skin.danger, style = MaterialTheme.typography.bodySmall,
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = open) { Text("Open profile") }
        TextButton(onClick = close) { Text("Done") }
    }
}

/** The same people as a list, and anyone else in your web by name. */
@Composable
private fun WebList(sky: Sky, pick: (String) -> Unit) {
    val session = LocalSession.current
    var name by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<List<Pair<String, String>>?>(null) }
    LaunchedEffect(name) {
        if (name.isBlank()) { found = null; return@LaunchedEffect }
        delay(250)
        found = runCatching {
            val list = JSONArray(session.core.webFind(name.trim()))
            (0 until list.length()).map { list.getJSONObject(it).run { getString("pubkey") to getString("name") } }
        }.getOrDefault(emptyList())
    }
    val everyone = remember(sky) { sky.stars.sortedWith(compareBy<Star> { it.flagged }.thenBy { it.ring }.thenByDescending { it.score }.thenByDescending { it.followedBy }) }
    LazyColumn(Modifier.fillMaxSize()) {
        item(key = "find") { OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth().padding(16.dp), placeholder = { Text("Find someone") }, singleLine = true) }
        val f = found
        if (f != null) {
            if (f.isEmpty()) item(key = "none") { Text("Nobody by that name in your web.", Modifier.padding(horizontal = 16.dp), color = Skin.muted) }
            items(f, key = { it.first }) { (key, who) -> Text(who, Modifier.fillMaxWidth().clickable { pick(key) }.padding(16.dp)) }
        } else items(everyone, key = { it.pubkey }) { s ->
            Row(Modifier.fillMaxWidth().clickable { pick(s.pubkey) }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Portrait(s, 36)
                Column {
                    Text(s.name, maxLines = 1, overflow = TextOverflow.Ellipsis, color = if (s.flagged) Skin.danger else Skin.text)
                    Text(about(s), color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                }
            }
        }
        item(key = "end") { Spacer(Modifier.navigationBarsPadding()) }
    }
}

@Composable
private fun WebChanges(changes: Changes, pick: (Changed) -> Unit) {
    LazyColumn(Modifier.fillMaxSize()) {
        item(key = "since") {
            val day = DateFormat.getDateInstance().format(Date(changes.before * 1000))
            Text("Since $day" + if (changes.groups.isEmpty()) ": nobody joined or left." else "", Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp), color = Skin.muted, style = MaterialTheme.typography.bodySmall)
        }
        for ((head, people) in changes.groups) {
            item(key = head) { Text(head, Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleMedium) }
            items(people, key = { it.pubkey }) { p ->
                Row(Modifier.fillMaxWidth().clickable { pick(p) }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Portrait(p.name, p.picture, p.trusted, 36)
                    Column {
                        Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(p.about, color = Skin.muted, style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
        }
        item(key = "end") { Spacer(Modifier.navigationBarsPadding()) }
    }
}

/** How many pixels wide and high the shared picture is. */
private const val SIDE = 2160
/** People who get a face in it, at most, and how big. */
private const val FACES = 12
private const val FACE = 96f

/**
 * The picture you share: a square, always the same size. Nobody muted or
 * reported is in it, and nobody is named but you.
 */
private class Poster(private val sky: Sky, yaw: Float, pitch: Float) {
    private val eye = Eye(
        yaw, max(0.75f, pitch), Offset(SIDE / 2f, SIDE * (if (sky.rings[2] > 0) 0.45f else 0.47f)),
        SIDE * (if (sky.rings[2] > 0) 0.395f else 0.51f),
    )
    private val spots = spots(sky.stars.filter { !it.flagged }, eye, 1f, 2.1f)

    /** The best scored whose picture may load, none covering another or you. */
    val chosen: List<Spot> = buildList {
        fun clear(a: Offset, b: Offset, gap: Float) = max(abs(a.x - b.x), abs(a.y - b.y)) > gap
        val best = spots.filter { it.star.picture.startsWith("https://") && (it.star.trusted || Skin.strangerMedia) }
            .sortedWith(compareByDescending<Spot> { it.star.score }.thenByDescending { it.star.followedBy }.thenByDescending { it.star.glow })
        for (s in best) if (size < FACES && clear(s.at, eye.centre, 165f) && all { clear(s.at, it.at, FACE + 14) }) add(s)
    }

    fun draw(faces: Map<String, ImageBitmap>, me: ImageBitmap?, words: TextMeasurer, raven: Painter): ImageBitmap {
        val out = ImageBitmap(SIDE, SIDE)
        val one = Density(1f)
        fun text(s: String, size: Int, colour: Color, family: FontFamily, wide: Int = SIDE - 220): TextLayoutResult =
            words.measure(s, TextStyle(colour, size.sp, fontFamily = family), TextOverflow.Ellipsis, maxLines = 1, constraints = Constraints(maxWidth = wide), density = one)
        CanvasDrawScope().draw(one, LayoutDirection.Ltr, androidx.compose.ui.graphics.Canvas(out), Size(SIDE.toFloat(), SIDE.toFloat())) {
            drawRect(Skin.bg)
            web(spots, eye, sky.radii, 2f)
            fun face(at: Offset, size: Float, edge: Float, colour: Color, picture: ImageBitmap?, name: String) {
                drawCircle(Skin.bg, size / 2 + edge * 2, at)
                drawCircle(colour, size / 2 + edge, at)
                drawCircle(Skin.raised, size / 2, at)
                if (picture == null) {
                    val initial = text(name.take(1).uppercase(), (size * 0.5f).toInt(), Skin.muted, Skin.display)
                    drawText(initial, topLeft = Offset(at.x - initial.size.width / 2, at.y - initial.size.height / 2))
                    return
                }
                val round = Path().apply { addOval(androidx.compose.ui.geometry.Rect(at, size / 2)) }
                // The middle square of it.
                val side = min(picture.width, picture.height)
                clipPath(round) {
                    drawImage(
                        picture, IntOffset((picture.width - side) / 2, (picture.height - side) / 2), IntSize(side, side),
                        IntOffset((at.x - size / 2).toInt(), (at.y - size / 2).toInt()), IntSize(size.toInt() + 1, size.toInt() + 1),
                    )
                }
            }
            for (s in chosen) faces[s.star.pubkey]?.let { face(s.at, FACE, 4f, if (s.star.ring == 1) Skin.link else Skin.muted, it, "") }
            face(eye.centre, 190f, 5f, Skin.accent, me, sky.name)

            val title = text(sky.name, 104, Skin.text, Skin.display)
            drawText(title, topLeft = Offset(110f, 96f))
            drawText(text("Web of trust", 52, Skin.muted, Skin.body), topLeft = Offset(110f, 102f + title.size.height))

            // How many are in each ring.
            val columns = counts(sky, "I follow").filter { it.second > 0 }.map { (colour, n, label) -> Triple(colour, text(count(n), 80, Skin.text, Skin.display), text(label, 40, Skin.muted, Skin.body)) }
            val widths = columns.map { (_, n, label) -> max(n.size.width, label.size.width + 36) }
            var x = (SIDE - widths.sum() - 110f * (columns.size - 1)) / 2
            for ((i, c) in columns.withIndex()) {
                val (colour, n, label) = c
                drawText(n, topLeft = Offset(x + (widths[i] - n.size.width) / 2, SIDE - 330f))
                val left = x + (widths[i] - label.size.width - 36) / 2
                val top = SIDE - 330f + n.size.height
                drawCircle(colour, 10f, Offset(left + 10, top + label.size.height / 2))
                drawText(label, topLeft = Offset(left + 36, top))
                x += widths[i] + 110
            }

            translate(110f, SIDE - 130f) { with(raven) { draw(Size(56f, 56f), colorFilter = ColorFilter.tint(Skin.accent)) } }
            val ranked = sky.rankedAt > 0
            drawText(text("Nevermore" + if (ranked) "  ·  ranked by TrustR" else "", 40, Skin.text, Skin.body), topLeft = Offset(184f, SIDE - 128f))
            val day = text(DateFormat.getDateInstance(DateFormat.LONG).format(if (ranked) Date(sky.rankedAt * 1000) else Date()), 40, Skin.muted, Skin.body)
            drawText(day, topLeft = Offset(SIDE - 110f - day.size.width, SIDE - 128f))
        }
        return out
    }
}

/** A picture from the web, or null if it doesn't come within ten seconds. */
private suspend fun picture(context: Context, url: String): ImageBitmap? = withTimeoutOrNull(10_000) {
    if (!url.startsWith("https://")) return@withTimeoutOrNull null
    val asked = ImageRequest.Builder(context).data(url).size(256).allowHardware(false).build()
    runCatching { SingletonImageLoader.get(context).execute(asked).image?.toBitmap()?.asImageBitmap() }.getOrNull()
}

/** See the picture before it goes anywhere: post it, or hand it to another app. */
@Composable
private fun ShareWeb(sky: Sky, yaw: Float, pitch: Float, close: () -> Unit, post: (android.net.Uri, String) -> Unit) {
    val context = LocalContext.current
    val session = LocalSession.current
    val words = rememberTextMeasurer(0)
    val raven = painterResource(R.drawable.ic_notify)
    // As it was when Share was pressed. Other people's pictures are off each time.
    val poster = remember { Poster(sky, yaw, pitch) }
    var faces by remember { mutableStateOf(false) }
    var made by remember { mutableStateOf<ImageBitmap?>(null) }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf("") }
    LaunchedEffect(faces) {
        made = null
        val (me, others) = coroutineScope {
            val mine = async { picture(context, sky.picture) }
            val theirs = if (faces) poster.chosen.map { s -> async { s.star.pubkey to picture(context, s.star.picture) } } else emptyList()
            mine.await() to theirs.awaitAll().mapNotNull { (k, p) -> p?.let { k to it } }.toMap()
        }
        made = poster.draw(others, me, words, raven)
    }
    // Saved where the other app may read it, then `done`.
    val save: ((android.net.Uri) -> Unit) -> Unit = { done ->
        val bitmap = made
        if (bitmap != null) {
            busy = true
            problem = ""
            session.scope.launch {
                val uri = withContext(Dispatchers.IO) {
                    runCatching {
                        val file = File(File(context.cacheDir, "shared").apply { mkdirs() }, "web-of-trust.png")
                        file.outputStream().use { check(bitmap.asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)) }
                        FileProvider.getUriForFile(context, context.packageName + ".files", file)
                    }.getOrNull()
                }
                busy = false
                if (uri == null) problem = "Couldn't make the picture." else done(uri)
            }
        }
    }
    AlertDialog(
        onDismissRequest = close,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Box(Modifier.fillMaxWidth().aspectRatio(1f).border(1.dp, Skin.line).background(Skin.bg), contentAlignment = Alignment.Center) {
                    val bitmap = made
                    if (bitmap != null) Image(bitmap, "A picture of your web of trust", Modifier.fillMaxSize()) else Text("Loading pictures…", color = Skin.muted)
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Add top people's pictures", Modifier.weight(1f))
                    Switch(faces, { faces = it })
                }
                if (problem.isNotEmpty()) Text(problem, color = Skin.danger)
            }
        },
        confirmButton = {
            Button(enabled = made != null && !busy, onClick = {
                save { post(it, "My web of trust in Nevermore" + if (sky.rankedAt > 0) ", ranked by TrustR." else ".") }
            }) { Text("Post…") }
        },
        dismissButton = {
            TextButton(onClick = close) { Text("Cancel") }
            TextButton(enabled = made != null && !busy, onClick = {
                save { uri ->
                    // (The clip lets the share sheet show it, too.)
                    val send = Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    send.clipData = ClipData.newRawUri(null, uri)
                    runCatching { context.startActivity(Intent.createChooser(send, null)) }.onFailure { problem = "No app here takes pictures." }
                }
            }) { Text("Other apps…") }
        },
    )
}
