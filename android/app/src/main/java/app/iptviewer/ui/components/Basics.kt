// The small pieces every screen uses, sized and coloured as in mockup/phone.css.
package app.iptviewer.ui.components

import app.iptviewer.ui.W600
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.animation.core.animateFloat
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W400
import app.iptviewer.ui.W800
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import coil3.compose.AsyncImage

/** The IPTViewer wordmark: bold IPT, the shared V in coral, light iewer. */
@Composable
fun Logo(size: TextUnit = 22.sp, modifier: Modifier = Modifier) {
    val text = buildAnnotatedString {
        withStyle(SpanStyle(fontWeight = W800)) { append("IPT") }
        withStyle(SpanStyle(fontWeight = W800, color = Cinema.Coral)) { append("V") }
        withStyle(SpanStyle(fontWeight = W400)) { append("iewer") }
    }
    T(text, Type.Logo.copy(fontSize = size, lineHeight = size * 1.25f, letterSpacing = (-0.02).em), modifier, maxLines = 1)
}

/** A 48 dp round icon button (the header's Search and Back). */
@Composable
fun IconButton(
    ic: Ic,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = Cinema.Text,
    base: Color = Color.Transparent,
    iconSize: Dp = 24.dp,
    focusRequester: FocusRequester? = null,
) {
    Pressable(
        onClick = onClick,
        modifier = modifier.size(48.dp),
        shape = CircleShape,
        base = base,
        look = FocusLook.Fill,
        focusRequester = focusRequester,
        contentAlignment = Alignment.Center,
    ) { look ->
        Icon(ic, look.text(tint), iconSize)
    }
}

/** The header row: optional Back, the title, then the actions at the end (Search, profile). */
@Composable
fun Header(
    title: String,
    onBack: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
    actions: @Composable RowScope.() -> Unit = {},
) {
    Row(
        modifier.fillMaxWidth().height(56.dp).padding(start = if (onBack != null) 4.dp else 16.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (onBack != null) IconButton(Ic.Back, "Back", onBack)
        T(title, Type.Header, Modifier.weight(1f), maxLines = 1)
        actions()
    }
}

/** The profile circle: the open provider's first letter; opens the profile menu. */
@Composable
fun ProfileCircle(name: String, onClick: () -> Unit, modifier: Modifier = Modifier, box: Dp = 48.dp, circle: Dp = 36.dp, letter: TextUnit = 16.sp, fill: Color = Cinema.On) {
    Pressable(onClick = onClick, modifier = modifier.size(box), shape = CircleShape, look = FocusLook.Ring, contentAlignment = Alignment.Center) { look ->
        Box(Modifier.size(circle).clip(CircleShape).background(if (look.pressed || look.focused) Cinema.Pressed.compositeOn(fill) else fill), contentAlignment = Alignment.Center) {
            T(name.trim().take(1).uppercase().ifEmpty { "A" }, Type.BodyStrong.copy(fontSize = letter, lineHeight = letter * 1.3f, fontWeight = if (box > 48.dp) W600 else W800), maxLines = 1)
        }
    }
}

/**
 * The refresh button (not in the mockup; the PC's top bar has it): a circle like the profile
 * circle, before it. While the catalogue is refreshed its arrows turn in coral, once a second;
 * then a tick (done) or a warning sign (failed) shows for a moment.
 */
@Composable
fun RefreshCircle(state: app.iptviewer.services.RefreshState, onClick: () -> Unit, modifier: Modifier = Modifier, box: Dp = 48.dp, circle: Dp = 36.dp, icon: Dp = 20.dp, fill: Color = Cinema.On) {
    val busy = state == app.iptviewer.services.RefreshState.BUSY
    Pressable(onClick = onClick, modifier = modifier.size(box), shape = CircleShape, look = FocusLook.Ring, contentAlignment = Alignment.Center) { look ->
        Box(Modifier.size(circle).clip(CircleShape).background(if (look.pressed || look.focused) Cinema.Pressed.compositeOn(fill) else fill), contentAlignment = Alignment.Center) {
            val tint = when (state) {
                app.iptviewer.services.RefreshState.BUSY -> Cinema.Coral
                app.iptviewer.services.RefreshState.OK -> Cinema.Ok
                app.iptviewer.services.RefreshState.FAILED -> Cinema.CoralText
                app.iptviewer.services.RefreshState.IDLE -> Cinema.Text
            }
            val ic = when (state) {
                app.iptviewer.services.RefreshState.OK -> Ic.Check
                app.iptviewer.services.RefreshState.FAILED -> Ic.Warn
                else -> Ic.Refresh
            }
            if (busy) {
                val t = androidx.compose.animation.core.rememberInfiniteTransition(label = "refresh")
                val turn by t.animateFloat(
                    0f, 360f,
                    androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(1_000, easing = androidx.compose.animation.core.LinearEasing)),
                    label = "turn",
                )
                Icon(ic, tint, icon, Modifier.graphicsLayer { rotationZ = turn })
            } else {
                Icon(ic, tint, icon)
            }
        }
    }
}

/** The big buttons (.cta): plain glass or coral (primary), 46 dp tall. */
@Composable
fun Cta(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    primary: Boolean = false,
    ic: Ic? = null,
    padding: Dp = 20.dp,
    focusRequester: FocusRequester? = null,
    enabled: Boolean = true,
) {
    Pressable(
        onClick = onClick,
        modifier = modifier.height(46.dp),
        shape = RoundedCornerShape(9.dp),
        base = if (primary) Cinema.Coral else Cinema.Glass,
        look = FocusLook.Cta,
        focusRequester = focusRequester,
        enabled = enabled,
    ) { look ->
        val color = if (look.focused) Cinema.FocusText else if (primary) Cinema.OnCoral else Cinema.Text
        Row(Modifier.fillMaxHeight().padding(horizontal = padding), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
            if (ic != null) Icon(ic, color, 18.dp)
            T(text, if (primary) Type.ButtonStrong else Type.Button, color = color, maxLines = 1)
        }
    }
}

/** A progress bar (.bar): coral over a dark track. [pct] 0–100. */
@Composable
fun ProgressBar(pct: Double, modifier: Modifier = Modifier, height: Dp = 3.dp, track: Color = Cinema.Track, shape: Shape = RoundedCornerShape(2.dp)) {
    Box(modifier.fillMaxWidth().height(height).clip(shape).background(track)) {
        val f = (pct / 100.0).coerceIn(0.0, 1.0).toFloat()
        if (f > 0f) Box(Modifier.fillMaxWidth(f).fillMaxHeight().background(Cinema.Coral))
    }
}

/** A coloured square (.dot): the channel's colour where it has no logo. */
@Composable
fun Dot(colour: String, size: Dp = 9.dp, height: Dp = size, radius: Dp = 2.dp, picture: String = "", modifier: Modifier = Modifier) {
    Box(modifier.width(size).height(height).clip(RoundedCornerShape(radius)).background(Cinema.parse(colour))) {
        if (picture.isNotEmpty()) Picture(picture, Modifier.fillMaxSize(), fit = height == size)
    }
}

/**
 * A picture from an address (poster, logo, left-off picture), over whatever is behind it:
 * the tile's colour shows until it arrives, and stays when it fails.
 */
@Composable
fun Picture(url: String, modifier: Modifier = Modifier, fit: Boolean = false, alignTopFifth: Boolean = true) {
    if (url.isEmpty()) return
    AsyncImage(
        model = url,
        contentDescription = null,
        contentScale = if (fit) ContentScale.Fit else ContentScale.Crop,
        alignment = if (alignTopFifth && !fit) BiasAlignment(0f, -0.6f) else Alignment.Center,
        modifier = modifier,
    )
}

/**
 * The tile's art (.art): its colour with two soft shapes, the title at the bottom, and the
 * poster on top when there is one.
 */
@Composable
fun Art(
    colour: String,
    title: String,
    picture: String,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(9.dp),
    titleStyle: androidx.compose.ui.text.TextStyle = Type.ArtTitle,
    pad: Dp = 10.dp,
    showTitle: Boolean = true,
    content: @Composable BoxScope.() -> Unit = {},
) {
    Box(modifier.clip(shape).background(Cinema.parse(colour))) {
        Canvas(Modifier.fillMaxSize()) {
            // ::before: a light circle at the top right
            val r = size.width * 0.35f
            drawCircle(Color(0x14FFFFFF), r, Offset(size.width * 0.85f, -size.height * 0.3f + r))
            // ::after: a dark wide oval at the bottom
            drawOval(
                Color(0x38000000),
                topLeft = Offset(-size.width * 0.1f, size.height * 0.75f),
                size = Size(size.width * 1.2f, size.height * 0.7f),
            )
        }
        if (showTitle) T(title, titleStyle, Modifier.align(Alignment.BottomStart).padding(pad), maxLines = 3)
        if (picture.isNotEmpty()) Picture(picture, Modifier.fillMaxSize())
        content()
    }
}

/** Space as tall as given. */
@Composable
fun Gap(h: Dp) = Spacer(Modifier.height(h))

/** The empty-state paragraph (.empty). */
@Composable
fun Empty(text: String, modifier: Modifier = Modifier) {
    T(text, Type.Paragraph, modifier.padding(horizontal = 16.dp, vertical = 24.dp))
}

/** A section heading (h2): 17 / 22, 800, 26 dp above, 12 below. */
@Composable
fun H2(text: String, modifier: Modifier = Modifier) {
    T(text, Type.Row, modifier.padding(start = 16.dp, end = 16.dp, top = 26.dp, bottom = 12.dp), maxLines = 1)
}

/** The "Live" badge in the player's kicker; "LIVE" before a Continue watching live TV caption. */
@Composable
fun LiveBadge(text: String = "Live") {
    Box(Modifier.padding(end = 8.dp).clip(RoundedCornerShape(4.dp)).background(Cinema.LiveRed).padding(horizontal = 7.dp, vertical = 1.dp)) {
        T(text, Type.Small.copy(color = Color.White, fontWeight = W800), maxLines = 1)
    }
}

/** A loading spinner: a coral arc turning. */
@Composable
fun Spinner(modifier: Modifier = Modifier, size: Dp = 40.dp) {
    val t = androidx.compose.animation.core.rememberInfiniteTransition(label = "spin")
    val a = t.animateFloat(
        0f, 360f,
        androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(900, easing = androidx.compose.animation.core.LinearEasing)),
        label = "angle",
    )
    Canvas(modifier.size(size)) {
        drawArc(Cinema.Coral, a.value, 270f, false, style = androidx.compose.ui.graphics.drawscope.Stroke(width = 4.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round))
    }
}

/** A line of text that takes the rest of a row. */
@Composable
fun RowScope.Fill(text: String, style: androidx.compose.ui.text.TextStyle, color: Color = Color.Unspecified) {
    T(text, style, Modifier.weight(1f), color = color, maxLines = 1)
}

/** For rows that must stay at least a touch target tall. */
fun Modifier.touchRow(min: Dp = 48.dp): Modifier = this.heightIn(min = min)

/** [this] (a see-through colour) laid over [under]. */
fun Color.compositeOn(under: Color): Color {
    val a = alpha
    return Color(under.red * (1 - a) + red * a, under.green * (1 - a) + green * a, under.blue * (1 - a) + blue * a, under.alpha)
}
