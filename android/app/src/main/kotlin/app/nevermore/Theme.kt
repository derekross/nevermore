package app.nevermore

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/** The desktop's Gothic skin: its colours and typefaces. */
object Skin {
    val bg = Color(0xFF08070B)
    val raised = Color(0xFF1A1424)
    val line = Color(0xFF241D2E)
    val text = Color(0xFFECE6F3)
    val muted = Color(0xFFA89EB6)
    val link = Color(0xFFB48CFF)
    val accent = Color(0xFF9A5CFF)
    val danger = Color(0xFFE0566B)

    val display = FontFamily(
        Font(R.font.imfelldwpica_regular),
        Font(R.font.imfelldwpica_italic, style = FontStyle.Italic),
    )
    val body = FontFamily(
        Font(R.font.spectral_regular),
        Font(R.font.spectral_italic, style = FontStyle.Italic),
        Font(R.font.spectral_medium, FontWeight.Medium),
        Font(R.font.spectral_semibold, FontWeight.SemiBold),
    )
}

@Composable
fun NevermoreTheme(content: @Composable () -> Unit) {
    val colors = darkColorScheme(
        primary = Skin.accent,
        onPrimary = Skin.bg,
        background = Skin.bg,
        onBackground = Skin.text,
        surface = Skin.bg,
        onSurface = Skin.text,
        surfaceVariant = Skin.raised,
        onSurfaceVariant = Skin.muted,
        outline = Skin.line,
        outlineVariant = Skin.line,
        error = Skin.danger,
    )
    val base = Typography()
    val type = Typography(
        headlineSmall = base.headlineSmall.copy(fontFamily = Skin.display, fontSize = 26.sp),
        titleLarge = base.titleLarge.copy(fontFamily = Skin.display),
        titleMedium = base.titleMedium.copy(fontFamily = Skin.body, fontWeight = FontWeight.SemiBold),
        titleSmall = base.titleSmall.copy(fontFamily = Skin.body, fontSize = 15.sp),
        bodyLarge = TextStyle(fontFamily = Skin.body, fontSize = 17.sp, lineHeight = 24.sp),
        bodyMedium = TextStyle(fontFamily = Skin.body, fontSize = 15.sp, lineHeight = 21.sp),
        bodySmall = TextStyle(fontFamily = Skin.body, fontSize = 13.sp, lineHeight = 18.sp),
        labelLarge = base.labelLarge.copy(fontFamily = Skin.body, fontSize = 15.sp),
        labelMedium = base.labelMedium.copy(fontFamily = Skin.body, fontSize = 13.sp),
        labelSmall = base.labelSmall.copy(fontFamily = Skin.body, fontSize = 12.sp),
    )
    MaterialTheme(colorScheme = colors, typography = type, content = content)
}
