package app.nevermore

import androidx.lifecycle.repeatOnLifecycle
import android.app.Activity
import android.content.Context
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** A skin's colours, typefaces and corners. */
class Look(
    val bg: Color, val raised: Color, val line: Color, val text: Color, val muted: Color,
    val link: Color, val accent: Color, val onAccent: Color, val danger: Color,
    val display: FontFamily, val body: FontFamily, val radius: Int, val dark: Boolean = true,
) {
    /** This skin with your accent colour (links a little lighter, as on the desktop). */
    fun accented(c: Color) = Look(
        bg, raised, line, text, muted,
        link = lerp(c, Color.White, 0.3f), accent = c, // (0.18 is where dark text and white text contrast equally.)
        onAccent = if (c.luminance() > 0.18f) Color(0xFF08070B) else Color.White,
        danger = danger, display = display, body = body, radius = radius, dark = dark,
    )
}

@OptIn(androidx.compose.ui.text.ExperimentalTextApi::class)
private fun variable(font: Int, vararg weights: Int) = FontFamily(
    weights.map { w -> Font(font, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w))) },
)

private val fell = FontFamily(Font(R.font.imfelldwpica_regular), Font(R.font.imfelldwpica_italic, style = FontStyle.Italic))
private val spectral = FontFamily(
    Font(R.font.spectral_regular),
    Font(R.font.spectral_italic, style = FontStyle.Italic),
    Font(R.font.spectral_medium, FontWeight.Medium),
    Font(R.font.spectral_semibold, FontWeight.SemiBold),
)

/** The desktop's Gothic skin. */
private val Gothic = Look(
    bg = Color(0xFF08070B), raised = Color(0xFF1A1424), line = Color(0xFF241D2E), text = Color(0xFFECE6F3),
    muted = Color(0xFFA89EB6), link = Color(0xFFB48CFF), accent = Color(0xFF9A5CFF), onAccent = Color(0xFF08070B),
    danger = Color(0xFFE0566B), display = fell, body = spectral, radius = 0,
)

/** The desktop's Neon skin (its glass surfaces as the solid colours they come to). */
private val Neon = Look(
    bg = Color(0xFF040308), raised = Color(0xFF16151A), line = Color(0xFF1D1C21), text = Color(0xFFEFEAF7),
    muted = Color(0xFFBCB3CC), link = Color(0xFFD4B8FF), accent = Color(0xFF8E44FF), onAccent = Color.White,
    danger = Color(0xFFFF7891), display = variable(R.font.unbounded_variable, 400, 700),
    body = variable(R.font.manrope_variable, 400, 500, 600), radius = 18,
)

/** Your phone's own colours (its wallpaper, light or dark) and typeface. */
private fun system(c: ColorScheme, dark: Boolean) = Look(
    bg = c.background, raised = c.surfaceVariant, line = c.outlineVariant, text = c.onBackground,
    muted = c.onSurfaceVariant, link = c.primary, accent = c.primary, onAccent = c.onPrimary,
    danger = c.error, display = FontFamily.Default, body = FontFamily.Default, radius = 14, dark = dark,
)

/**
 * How the app looks on this phone. Kept here, not in your account: the
 * desktop and the phone each keep their own skin.
 */
object Skin {
    val names = listOf("gothic" to "Gothic", "neon" to "Neon", "system" to "System")
    val sizes = listOf(0.9f to "Small", 1f to "Default", 1.12f to "Large", 1.25f to "Larger")

    var name by mutableStateOf("gothic")
        private set
    var scale by mutableFloatStateOf(1f)
        private set
    /** Load pictures and previews from people you don't follow. */
    var strangerMedia by mutableStateOf(false)
        private set
    var autoplayGifs by mutableStateOf(true)
        private set
    /** Videos from people you follow start by themselves (off to begin with: a phone may be on mobile data). */
    var autoplayVideos by mutableStateOf(false)
        private set
    /** Videos start without sound; unmuting one remembers that. */
    var videoMuted by mutableStateOf(true)
        private set
    /** Your accent colour for each skin (ARGB); none means the skin's own. */
    private val accents = mutableStateMapOf<String, Int>()
    val accentChoices = listOf(
        "Default" to null, "Ember" to 0xFFE0566B.toInt(), "Amber" to 0xFFE8A33D.toInt(), "Moss" to 0xFF6FBF73.toInt(),
        "Tide" to 0xFF3FB8C4.toInt(), "Cobalt" to 0xFF5B7CFF.toInt(), "Orchid" to 0xFFD36EE6.toInt(), "Bone" to 0xFFD9CFBF.toInt(),
    )
    /** The accent you chose for the skin in use (the System skin keeps the phone's). */
    val accentChoice: Int? get() = if (name == "system") null else accents[name]
    internal var look by mutableStateOf(Gothic)

    val bg get() = look.bg
    val raised get() = look.raised
    val line get() = look.line
    val text get() = look.text
    val muted get() = look.muted
    val link get() = look.link
    val accent get() = look.accent
    val onAccent get() = look.onAccent
    val danger get() = look.danger
    val display get() = look.display
    val body get() = look.body

    private fun prefs(context: Context) = context.getSharedPreferences("look", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val p = prefs(context)
        name = p.getString("skin", "gothic") ?: "gothic"
        scale = p.getFloat("scale", 1f)
        strangerMedia = p.getBoolean("strangerMedia", false)
        autoplayGifs = p.getBoolean("autoplayGifs", true)
        autoplayVideos = p.getBoolean("autoplayVideos", false)
        videoMuted = p.getBoolean("videoMuted", true)
        for (skin in listOf("gothic", "neon")) if (p.contains("accent_$skin")) accents[skin] = p.getInt("accent_$skin", 0)
    }

    fun accent(context: Context, colour: Int?) {
        if (name == "system") return
        val edit = prefs(context).edit()
        if (colour == null) { accents.remove(name); edit.remove("accent_$name") } else { accents[name] = colour; edit.putInt("accent_$name", colour) }
        edit.apply()
    }

    fun playGifs(context: Context, on: Boolean) {
        autoplayGifs = on
        prefs(context).edit().putBoolean("autoplayGifs", on).apply()
    }

    fun playVideos(context: Context, on: Boolean) {
        autoplayVideos = on
        prefs(context).edit().putBoolean("autoplayVideos", on).apply()
    }

    fun muteVideos(context: Context, on: Boolean) {
        videoMuted = on
        prefs(context).edit().putBoolean("videoMuted", on).apply()
    }

    fun pick(context: Context, skin: String) {
        name = skin
        prefs(context).edit().putString("skin", skin).apply()
    }

    fun size(context: Context, factor: Float) {
        scale = factor
        prefs(context).edit().putFloat("scale", factor).apply()
    }

    fun loadStrangers(context: Context, on: Boolean) {
        strangerMedia = on
        prefs(context).edit().putBoolean("strangerMedia", on).apply()
    }
}

@Composable
fun NevermoreTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val systemDark = isSystemInDarkTheme()
    val accent = Skin.accentChoice
    val look = remember(Skin.name, systemDark, accent) { when (Skin.name) {
        "neon" -> Neon
        "system" -> system(
            when {
                Build.VERSION.SDK_INT >= 31 && systemDark -> dynamicDarkColorScheme(context)
                Build.VERSION.SDK_INT >= 31 -> dynamicLightColorScheme(context)
                systemDark -> darkColorScheme()
                else -> lightColorScheme()
            },
            systemDark,
        )
        else -> Gothic
    }.let { if (accent != null) it.accented(Color(accent)) else it } }
    // Everything reads its colours from Skin.
    if (Skin.look !== look) Skin.look = look
    // The clock and icons at the top of the screen, and the bar at the
    // bottom, are drawn to be read on the skin (not on the phone's theme).
    val view = LocalView.current
    SideEffect {
        (view.context as? Activity)?.window?.let { window ->
            WindowCompat.getInsetsController(window, view).apply {
                isAppearanceLightStatusBars = !look.dark
                isAppearanceLightNavigationBars = !look.dark
            }
        }
    }
    val colors = (if (look.dark) darkColorScheme() else lightColorScheme()).copy(
        primary = look.accent,
        onPrimary = look.onAccent,
        background = look.bg,
        onBackground = look.text,
        surface = look.bg,
        onSurface = look.text,
        surfaceVariant = look.raised,
        onSurfaceVariant = look.muted,
        surfaceContainer = look.raised,
        surfaceContainerHigh = look.raised,
        surfaceContainerHighest = look.raised,
        surfaceContainerLow = look.bg,
        // Text-field and button outlines: the divider colour was all but
        // invisible on the background (about 1.2:1), so you couldn't see
        // where a field was. Halfway to the muted text colour is over 3:1.
        outline = androidx.compose.ui.graphics.lerp(look.line, look.muted, 0.5f),
        outlineVariant = look.line,
        error = look.danger,
    )
    val base = Typography()
    val type = Typography(
        displaySmall = base.displaySmall.copy(fontFamily = look.display),
        headlineSmall = base.headlineSmall.copy(fontFamily = look.display, fontSize = if (look === Gothic) 26.sp else 22.sp),
        titleLarge = base.titleLarge.copy(fontFamily = look.display, fontSize = if (look === Gothic) 22.sp else 19.sp),
        titleMedium = base.titleMedium.copy(fontFamily = look.body, fontWeight = FontWeight.SemiBold),
        titleSmall = base.titleSmall.copy(fontFamily = look.body, fontSize = 15.sp),
        bodyLarge = TextStyle(fontFamily = look.body, fontSize = 17.sp, lineHeight = 24.sp),
        bodyMedium = TextStyle(fontFamily = look.body, fontSize = 15.sp, lineHeight = 21.sp),
        bodySmall = TextStyle(fontFamily = look.body, fontSize = 13.sp, lineHeight = 18.sp),
        labelLarge = base.labelLarge.copy(fontFamily = look.body, fontSize = 15.sp),
        labelMedium = base.labelMedium.copy(fontFamily = look.body, fontSize = 13.sp),
        labelSmall = base.labelSmall.copy(fontFamily = look.body, fontSize = 12.sp),
    )
    val corner = RoundedCornerShape(look.radius.dp)
    val shapes = Shapes(extraSmall = corner, small = corner, medium = corner, large = corner, extraLarge = corner)
    // The text size you chose, on top of the phone's own font size setting.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale * Skin.scale)) {
        MaterialTheme(colorScheme = colors, typography = type, shapes = shapes, content = content)
    }
}

/** For fields you write sentences in: the keyboard starts each one with a capital. */
/**
 * Work that repeats for as long as a screen is open, but only while the app
 * is on screen: it stops when you leave and starts again when you're back.
 */
@Composable
fun WhileShown(vararg keys: Any?, block: suspend kotlinx.coroutines.CoroutineScope.() -> Unit) {
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    androidx.compose.runtime.LaunchedEffect(owner, *keys) {
        owner.lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED, block)
    }
}

/** While this is shown, the screen stays out of screenshots, recordings and the recent-apps picture. */
@Composable
fun KeptPrivate() {
    val window = (androidx.compose.ui.platform.LocalContext.current as? android.app.Activity)?.window
    androidx.compose.runtime.DisposableEffect(window) {
        window?.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE)
        onDispose { window?.clearFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE) }
    }
}

val Prose = androidx.compose.foundation.text.KeyboardOptions(capitalization = androidx.compose.ui.text.input.KeyboardCapitalization.Sentences)
