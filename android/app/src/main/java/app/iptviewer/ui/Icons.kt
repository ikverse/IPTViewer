package app.iptviewer.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The app's icons: the same 24×24 paths as the PC and Samsung apps
 * (samsung/ui/components/dom.ts), plus the bottom bar's from the mockup.
 */
enum class Ic(val path: String, val fill: Boolean, val stroke: Boolean, val round: Boolean = false) {
    ChevronLeft("M15 5L8 12L15 19", false, true),
    ChevronRight("M9 5L16 12L9 19", false, true),
    Expand("M4 9V4H9M15 4H20V9M20 15V20H15M9 20H4V15", false, true),
    Search("M18 11A7 7 0 1 1 4 11A7 7 0 1 1 18 11ZM20 20L16 16", false, true),
    Play("M7 5L19 12L7 19Z", true, false),
    Pause("M6 5H10V19H6ZM14 5H18V19H14Z", true, false),
    Back("M19 12H5M11 6L5 12L11 18", false, true),
    Prev("M6 5H8V19H6ZM20 5V19L9 12Z", true, false),
    Next("M16 5H18V19H16ZM4 5V19L15 12Z", true, false),
    Star("M12 3.5L14.6 8.9L20.5 9.7L16.2 13.8L17.2 19.6L12 16.9L6.8 19.6L7.8 13.8L3.5 9.7L9.4 8.9Z", false, true, true),
    StarOn("M12 3.5L14.6 8.9L20.5 9.7L16.2 13.8L17.2 19.6L12 16.9L6.8 19.6L7.8 13.8L3.5 9.7L9.4 8.9Z", true, true, true),
    Heart("M12 20C12 20 3 14.6 3 8.8A4.6 4.6 0 0 1 12 6.6A4.6 4.6 0 0 1 21 8.8C21 14.6 12 20 12 20Z", false, true, true),
    HeartOn("M12 20C12 20 3 14.6 3 8.8A4.6 4.6 0 0 1 12 6.6A4.6 4.6 0 0 1 21 8.8C21 14.6 12 20 12 20Z", true, true, true),
    Cross("M6.5 6.5L17.5 17.5M17.5 6.5L6.5 17.5", false, true, true),
    Volume("M3.5 9H7.5L12.5 5V19L7.5 15H3.5ZM16 9A4 4 0 0 1 16 15M18.5 6A8 8 0 0 1 18.5 18", false, true, true),
    Muted("M3.5 9H7.5L12.5 5V19L7.5 15H3.5ZM16 9.5L21 14.5M21 9.5L16 14.5", false, true, true),
    Gear(
        "M19.36 10.11L21.89 10.5L21.89 13.5L19.36 13.89L18.54 15.87L20.05 17.93L17.93 20.05L15.87 18.54L13.89 19.36L13.5 21.89L10.5 21.89L10.11 19.36L8.13 18.54L6.07 20.05L3.95 17.93L5.46 15.87L4.64 13.89L2.11 13.5L2.11 10.5L4.64 10.11L5.46 8.13L3.95 6.07L6.07 3.95L8.13 5.46L10.11 4.64L10.5 2.11L13.5 2.11L13.89 4.64L15.87 5.46L17.93 3.95L20.05 6.07L18.54 8.13ZM15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12Z",
        false, true, true,
    ),
    Rewind("M3.5 4V9H8.5M4 9A8.5 8.5 0 1 1 3.6 14.5", false, true, true),
    Forward("M20.5 4V9H15.5M20 9A8.5 8.5 0 1 0 20.4 14.5", false, true, true),
    List("M9 6H20M9 12H20M9 18H20M4.5 6H4.6M4.5 12H4.6M4.5 18H4.6", false, true, true),
    Layers("M12 3.5L21 8L12 12.5L3 8ZM3 12.5L12 17L21 12.5M3 16.5L12 21L21 16.5", false, true, true),
    Refresh("M20 11A8.1 8.1 0 0 0 4.5 9M4 5V9H8M4 13A8.1 8.1 0 0 0 19.5 15M20 19V15H16", false, true, true),
    Check("M5 12.5L10 17.5L19 7", false, true, true),
    Warn("M12 4L21 19.5H3ZM12 10V14M12 17V17.1", false, true, true),

    // the bottom bar (mockup/src/big-screen.js IC)
    Home("M4 11L12 4L20 11V20H15V14H9V20H4Z", false, true),
    Tv("M5 5H19A2 2 0 0 1 21 7V15A2 2 0 0 1 19 17H5A2 2 0 0 1 3 15V7A2 2 0 0 1 5 5ZM8 21H16", false, true),
    Film("M6 4H18A2 2 0 0 1 20 6V18A2 2 0 0 1 18 20H6A2 2 0 0 1 4 18V6A2 2 0 0 1 6 4ZM9 4V20M15 4V20", false, true),
    Series("M5 7H15A2 2 0 0 1 17 9V17A2 2 0 0 1 15 19H5A2 2 0 0 1 3 17V9A2 2 0 0 1 5 7ZM7 4H21V16", false, true);

    val vector: ImageVector by lazy {
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).addPath(
            pathData = addPathNodes(path),
            fill = if (fill) SolidColor(Color.Black) else null,
            stroke = if (stroke) SolidColor(Color.Black) else null,
            strokeLineWidth = if (stroke) 2f else 0f,
            strokeLineJoin = if (round) StrokeJoin.Round else StrokeJoin.Miter,
            strokeLineCap = if (round) StrokeCap.Round else StrokeCap.Butt,
        ).build()
    }
}

@Composable
fun Icon(ic: Ic, color: Color, size: Dp = 24.dp, modifier: Modifier = Modifier) {
    Image(
        painter = rememberVectorPainter(ic.vector),
        contentDescription = null,
        colorFilter = ColorFilter.tint(color),
        modifier = modifier.size(size),
    )
}
