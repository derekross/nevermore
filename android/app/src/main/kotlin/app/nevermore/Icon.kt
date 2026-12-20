package app.nevermore

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Icons the phone needs that the desktop's set doesn't have (24×24 stroke paths; Feather, MIT). */
object Glyph {
    const val reply = "M9 14 L4 9 l5 -5 M4 9 h10 a6 6 0 0 1 6 6 v4"
    const val repost = "M17 2 l4 4 -4 4 M3 11 V9 a3 3 0 0 1 3 -3 h15 M7 22 l-4 -4 4 -4 M21 13 v2 a3 3 0 0 1 -3 3 H3"
    const val heart = "M20.8 4.6 a5.5 5.5 0 0 0 -7.8 0 L12 5.7 l-1 -1.1 a5.5 5.5 0 0 0 -7.8 7.8 l1 1 L12 21.2 l7.8 -7.8 1 -1 a5.5 5.5 0 0 0 0 -7.8 z"
    const val zap = "M13 2 L3 14 h9 l-1 8 10 -12 h-9 z"
    const val menu = "M3 6h18M3 12h18M3 18h18"
    const val back = "M15 5l-7 7 7 7"
    const val more = "M5 12h.01M12 12h.01M19 12h.01"
    const val up = "M12 19V5M6 11l6-6 6 6"
    const val down = "M12 5v14M6 13l6 6 6-6"
    const val mic = "M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z M19 10v2a7 7 0 0 1-14 0v-2 M12 19v4 M8 23h8"
    const val play = "M7 4l12 8-12 8z"
    const val pause = "M6 4h4v16H6z M14 4h4v16h-4z"
    const val stop = "M6 6h12v12H6z"
    const val trash = "M3 6h18 M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6 M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"
    const val again = "M1 4v6h6 M3.5 15a9 9 0 1 0 2.1-9.4L1 10"
    const val gif = "M3 6h18v12H3zM10 10.5H8a1.5 1.5 0 0 0 0 3h2v-1.5M13 10v4M16 14v-4h2.5M16 12h2"
}

/** A stroke icon drawn from an SVG path on a 24×24 grid, as the desktop draws them. */
@Composable
fun Icon(path: String, tint: Color = Skin.muted, size: Dp = 22.dp, filled: Boolean = false, modifier: Modifier = Modifier) {
    val shape = remember(path) { PathParser().parsePathString(path).toPath() }
    Canvas(modifier.size(size)) {
        val k = this.size.width / 24f
        scale(k, k, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            if (filled) drawPath(shape, tint)
            drawPath(shape, tint, style = Stroke(width = 1.7f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

/** An icon to press: `label` is what a screen reader says. */
@Composable
fun IconButton(path: String, label: String, tint: Color = Skin.muted, enabled: Boolean = true, size: Dp = 22.dp, onClick: () -> Unit) {
    Box(
        Modifier.size(46.dp).clip(CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(path, if (enabled) tint else tint.copy(alpha = 0.35f), size) }
}

/** The back arrow at the top of a screen. */
@Composable
fun BackButton(onClick: () -> Unit) = IconButton(Glyph.back, "Back", onClick = onClick)
