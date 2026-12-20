// The wide layout (windows 600 dp and wider: tablets, unfolded foldables, a phone on its side)
// is the PC's layout, drawn in the PC's 1920-wide pixels and shrunk to the window, as the
// approved pictures in android/app/build/wide-preview show. Inside a stage one dp is one PC
// pixel, so the wide screens use the PC's sizes as they are.
package app.iptviewer.ui.layout

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

/** The rules of the wide layout, by the window's size in dp. */
object Stage {
    /** never smaller: body text stays about 16 dp and a 67 px control 44 dp */
    const val MIN_ZOOM = 0.66f

    /** k = max(0.66, min(w / 1920, h / 1080)) */
    fun zoom(widthDp: Float, heightDp: Float): Float = max(MIN_ZOOM, min(widthDp / 1920f, heightDp / 1080f))

    /** The stage's width in PC pixels. */
    fun width(widthDp: Float, heightDp: Float): Float = widthDp / zoom(widthDp, heightDp)

    /** The side margin in PC pixels: 80, or 48 under 1000 dp wide. */
    fun margin(widthDp: Float): Float = if (widthDp < 1000f) 48f else 80f

    /** Live TV's preview column: only from 1000 dp wide (under it a tap plays at once). */
    fun livePreview(widthDp: Float): Boolean = widthDp >= 1000f

    /** The clock shows the time only under 900 dp wide. */
    fun clockTimeOnly(widthDp: Float): Boolean = widthDp < 900f

    /** Upright windows stack the detail page (facts above the episodes). */
    fun portrait(widthDp: Float, heightDp: Float): Boolean = heightDp > widthDp

    /** A tap target of at least 44 dp, in PC pixels at this zoom (never under the PC's 67). */
    fun tapPx(zoom: Float): Float = max(67f, ceil(44f / zoom))

    /** How many tiles of at least [minPx] fit a row [rowPx] wide with [gapPx] between them, and how wide each is then. */
    fun fill(rowPx: Float, minPx: Float, gapPx: Float): Pair<Int, Float> {
        val n = max(1, ((rowPx + gapPx) / (minPx + gapPx)).toInt())
        return n to (rowPx - gapPx * (n - 1)) / n
    }
}

/** What the wide screens know about their stage, in PC pixels. */
data class StageInfo(val zoom: Float, val width: Float, val height: Float, val margin: Float, val widthDp: Float, val heightDp: Float) {
    val preview: Boolean get() = Stage.livePreview(widthDp)
    val portrait: Boolean get() = Stage.portrait(widthDp, heightDp)
    val timeOnly: Boolean get() = Stage.clockTimeOnly(widthDp)
    val narrow: Boolean get() = widthDp < 1000f
    val tap: Float get() = Stage.tapPx(zoom)
}

val LocalStage = staticCompositionLocalOf { StageInfo(1f, 1920f, 1080f, 80f, 1920f, 1080f) }

/** Draws [content] in PC pixels, shrunk by the window's zoom. [widthDp] and [heightDp]: the space it fills. */
@Composable
fun PcStage(widthDp: Float, heightDp: Float, content: @Composable () -> Unit) {
    val k = Stage.zoom(widthDp, heightDp)
    val base = LocalDensity.current
    val info = StageInfo(k, widthDp / k, heightDp / k, Stage.margin(widthDp), widthDp, heightDp)
    CompositionLocalProvider(
        LocalDensity provides Density(base.density * k, base.fontScale),
        LocalStage provides info,
        content = content,
    )
}
