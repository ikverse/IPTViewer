package app.iptviewer.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density

/**
 * The app's own fixed Cinema colours, from the approved mockup (mockup/phone.css,
 * mockup/styles.css) and brand/README.md. No Material look, no wallpaper colours.
 */
object Cinema {
    val Ground = Color(0xFF0B0B0F)
    val IconGround = Color(0xFF17171C)
    val Text = Color(0xFFF4F2EE)
    val Coral = Color(0xFFFF5A3C)

    /** kicker lines, "Filters understood", "Live" side labels */
    val CoralText = Color(0xFFFF8A72)

    /** text on a coral button */
    val OnCoral = Color(0xFF1A0A06)

    /** .meta */
    val Soft = Color(0xFFD6D2CA)

    /** .cap, .rsub, paragraph text */
    val Muted = Color(0xFFB9B4AA)

    /** .num, the bottom bar's resting labels, placeholders */
    val Dim = Color(0xFF8E8A82)

    /** panels, filter tabs, the search box, the sheet */
    val Surface = Color(0xFF17171C)

    /** the bottom bar's line, a chosen channel row */
    val Line = Color(0xFF1F1F26)

    /** an episode row */
    val Row = Color(0xFF141419)

    /** a chosen filter, a chosen option */
    val On = Color(0xFF2D2D37)

    /** the empty part of a progress bar */
    val Track = Color(0xFF2B2B33)

    val LiveRed = Color(0xFFD13A2A)

    /** a plain button: the text colour at 14% */
    val Glass = Color(0x24F4F2EE)

    /** a button while pressed */
    val Pressed = Color(0x2EF4F2EE)

    val Scrim = Color(0x99000000)

    /** focus with a keyboard or remote: white fill, dark text (big-screen style) */
    val FocusFill = Text
    val FocusText = Ground
    val FocusSub = Color(0xFF3A3A40)

    /** status dots on the Providers screen */
    val Good = Color(0xFF3CC46B)

    /** the refresh button's tick (the PC's T.ok, not in the mockup) */
    val Ok = Color(0xFF5DCAA5)
    val Waiting = Color(0xFF8E8A82)

    /** "#8A4B2A" from the brain; the ground when it cannot be read */
    fun parse(hex: String?): Color {
        if (hex.isNullOrBlank()) return Surface
        return runCatching {
            val h = hex.trim().removePrefix("#")
            val v = h.toLong(16)
            when (h.length) {
                6 -> Color(0xFF000000 or v)
                8 -> Color(v)
                else -> Surface
            }
        }.getOrDefault(Surface)
    }
}

/** Settings › Text size: Small about 10% smaller, Medium, Large about 20% bigger (as on Samsung). */
enum class TextSize(val label: String, val scale: Float) {
    SMALL("Small", 0.9f),
    MEDIUM("Medium", 1f),
    LARGE("Large", 1.2f);

    companion object {
        fun of(value: String?): TextSize = entries.firstOrNull { it.label == value } ?: MEDIUM
    }
}

val LocalTextSize = staticCompositionLocalOf { TextSize.MEDIUM }

/**
 * The whole app under one Text size: every `sp` grows or shrinks with it, the way the
 * Samsung app's `applyTextSize` scales the whole stage's text.
 */
@Composable
fun CinemaTheme(textSize: TextSize = TextSize.MEDIUM, content: @Composable () -> Unit) {
    val base = LocalDensity.current
    CompositionLocalProvider(
        LocalDensity provides Density(base.density, base.fontScale * textSize.scale),
        LocalTextSize provides textSize,
        content = content,
    )
}
