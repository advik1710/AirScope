package io.github.advik1710.airscope

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The same colors as frontend/css/variables.css. */
object Palette {
    val Deep = Color(0xFF0F0F10)
    val Surface = Color(0xFF141415)
    val Raised = Color(0xFF19191B)
    val Hover = Color(0xFF232325)
    val Line = Color(0x1AFFFFFF)
    val Text = Color(0xFFEDEDED)
    val Text2 = Color(0xFFA1A1A6)
    val Text3 = Color(0xFF8B8B91)
    val Accent = Color(0xFFF0A83C)
    val OnAccent = Color(0xFF1C1405)
    val Good = Color(0xFF4CC38A)
    val Bad = Color(0xFFEF6A6E)
    val Paper = Color(0xFFE6E3D8)
    val PaperLine = Color(0xFFBDB9AB)
    val Ink = Color(0xFF1C1C1A)
    val Ink2 = Color(0xFF57544A)
    val Emergency = Color(0xFFA3161B)

    fun altitude(band: Band) = when (band) {
        Band.GROUND, Band.UNKNOWN -> Color(0xFF85858B)
        Band.LOW -> Color(0xFF3FA58F)
        Band.MID -> Color(0xFF58B7C4)
        Band.HIGH -> Color(0xFF9CCBE8)
        Band.CRUISE -> Color(0xFFEDF4FB)
    }
}

class Fonts(private val sans: FontFamily, private val mono: FontFamily) {
    fun sans(size: Int, color: Color = Palette.Text, medium: Boolean = false, line: Int = size * 3 / 2) = style(sans, size, color, medium, line)
    fun mono(size: Int, color: Color = Palette.Text, medium: Boolean = false, line: Int = size * 3 / 2) = style(mono, size, color, medium, line)

    private fun style(family: FontFamily, size: Int, color: Color, medium: Boolean, line: Int) = TextStyle(
        color = color, fontSize = size.sp, lineHeight = line.sp, fontFamily = family,
        fontWeight = if (medium) FontWeight.Medium else FontWeight.Normal,
    )
}

val LocalFonts = staticCompositionLocalOf<Fonts> { error("No fonts") }

@Composable
fun AirScopeTheme(content: @Composable () -> Unit) {
    val assets = LocalContext.current.assets
    val fonts = remember(assets) {
        fun family(name: String) = FontFamily(
            Font("$name-Regular.ttf", assets, FontWeight.Normal), Font("$name-Medium.ttf", assets, FontWeight.Medium),
        )
        Fonts(family("IBMPlexSans"), family("IBMPlexMono"))
    }
    val colors = darkColorScheme(
        primary = Palette.Accent, onPrimary = Palette.OnAccent, background = Palette.Surface, onBackground = Palette.Text,
        surface = Palette.Surface, onSurface = Palette.Text,
    )
    MaterialTheme(colorScheme = colors) { CompositionLocalProvider(LocalFonts provides fonts, content = content) }
}

const val PLANE = "M12 2c.9 0 1.5 1.2 1.5 3v4.2l8 4.8v2l-8-2.4v4.6l2.5 1.9V22L12 20.9 8 22v-1.9l2.5-1.9v-4.6l-8 2.4v-2l8-4.8V5c0-1.8.6-3 1.5-3Z"

/** Interface icons from Lucide, plus the AirScope plane. */
object Icons {
    val Plane = ImageVector.Builder("Plane", 24.dp, 24.dp, 24f, 24f).addPath(addPathNodes(PLANE), fill = SolidColor(Color.White)).build()
    val Search = lines(circle(11, 11, 8), "m21 21-4.3-4.3")
    val Close = lines("M18 6 6 18", "m6 6 12 12")
    val About = lines(circle(12, 12, 10), "M12 16v-4", "M12 8h.01")
    val Settings = lines("M20 7h-9", "M14 17H5", circle(17, 17, 3), circle(7, 7, 3))
    val Plus = lines("M5 12h14", "M12 5v14")
    val Minus = lines("M5 12h14")
    val Locate = lines("M2 12h3", "M19 12h3", "M12 2v3", "M12 19v3", circle(12, 12, 7), circle(12, 12, 3))
    val Home = lines("m3 10 9-7 9 7v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z", "M9 21v-8h6v8")
    val Copy = lines("M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2Z", "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2")
    val Center = lines(circle(12, 12, 10), "M22 12h-4", "M6 12H2", "M12 6V2", "M12 22v-4")

    private fun circle(x: Int, y: Int, r: Int) = "M${x - r} ${y}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0"

    private fun lines(vararg paths: String) = ImageVector.Builder("Icon", 24.dp, 24.dp, 24f, 24f).apply {
        for (path in paths) addPath(
            addPathNodes(path), stroke = SolidColor(Color.White), strokeLineWidth = 1.5f,
            strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
        )
    }.build()
}
