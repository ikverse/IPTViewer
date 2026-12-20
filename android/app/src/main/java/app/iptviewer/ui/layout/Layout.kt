// Phone, foldable and tablet: the layout follows the window's width, never the device type,
// so folding, unfolding, turning and split-screen change it live.
package app.iptviewer.ui.layout

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.geometry.Rect

enum class WidthClass {
    /** a phone held upright, a folded foldable, a narrow split-screen half: exactly the phone mockup */
    NARROW,

    /** an unfolded foldable, a tablet, a phone on its side: the side bar and side-by-side screens */
    WIDE,
}

/** Narrow below 600 dp (the Android window size class "compact"), wide from there. */
fun widthClassOf(widthDp: Float): WidthClass = if (widthDp < WIDE_FROM_DP) WidthClass.NARROW else WidthClass.WIDE

const val WIDE_FROM_DP = 600f

/**
 * A fold or hinge, from androidx.window's FoldingFeature, in the window's pixels.
 * [separating]: the hinge splits the window in two (nothing may be drawn under it).
 */
@Immutable
data class Hinge(val bounds: Rect, val horizontal: Boolean, val halfOpened: Boolean, val separating: Boolean)

@Immutable
data class Posture(val hinge: Hinge? = null) {
    /** Half-folded with the fold across the screen: the player puts the video above the fold and the controls below. */
    val tabletop: Boolean get() = hinge != null && hinge.halfOpened && hinge.horizontal

    /** A hinge across the screen that nothing may be drawn under. */
    val horizontalGap: Rect? get() = hinge?.takeIf { it.horizontal && (it.separating || it.halfOpened) }?.bounds

    /** A hinge down the screen that nothing may be drawn under (book posture, dual screens). */
    val verticalGap: Rect? get() = hinge?.takeIf { !it.horizontal && it.separating }?.bounds

    companion object {
        val Flat = Posture()
    }
}

/** What every screen knows about the window. */
@Immutable
data class Window(val width: WidthClass, val widthDp: Float, val heightDp: Float, val posture: Posture) {
    val wide: Boolean get() = width == WidthClass.WIDE
}

val LocalWindow = staticCompositionLocalOf { Window(WidthClass.NARROW, 412f, 915f, Posture.Flat) }
