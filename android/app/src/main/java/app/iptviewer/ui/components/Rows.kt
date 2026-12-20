// Rows: sideways rows of tiles, channel rows, search results, episodes, options and settings.
package app.iptviewer.ui.components

import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import app.iptviewer.ui.focus.LocalMouse
import kotlinx.coroutines.launch

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.EpisodeRow
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W600
import app.iptviewer.ui.W800
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable

/** A titled row that scrolls sideways (.hscroll): 16 dp at the sides, 10 dp between tiles. */
@Composable
fun HRow(title: String, key: String, content: LazyListScope.() -> Unit) {
    Column(Modifier.fillMaxWidth()) {
        H2(title)
        val state = rememberLazyListState()
        HoverArrows(state) {
            LazyRow(
                state = state,
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.fillMaxWidth(),
                content = content,
            )
        }
    }
}

/**
 * With a mouse over a sideways row: arrows at its ends turn it by most of a screen (the PC's
 * row arrows). Touch swipes the row instead and never sees them.
 */
@Composable
fun HoverArrows(state: LazyListState, modifier: Modifier = Modifier, size: Dp = 40.dp, icon: Dp = 22.dp, edge: Dp = 6.dp, alignTop: Dp? = null, content: @Composable () -> Unit) {
    var over by remember { mutableStateOf(false) }
    val mouse = LocalMouse.current
    val scope = rememberCoroutineScope()
    Box(
        modifier.pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    val e = awaitPointerEvent()
                    when (e.type) {
                        PointerEventType.Enter, PointerEventType.Move -> over = true
                        PointerEventType.Exit -> over = false
                        else -> Unit
                    }
                }
            }
        },
    ) {
        content()
        if (mouse && over) {
            val place = if (alignTop != null) Modifier.padding(top = alignTop) else Modifier
            val turn: (Float) -> Unit = { dir -> scope.launch { state.animateScrollBy(dir * state.layoutInfo.viewportSize.width * 0.8f) } }
            if (state.canScrollBackward) RowArrow(Ic.ChevronLeft, "Back", { turn(-1f) }, size, icon, Modifier.align(if (alignTop != null) Alignment.TopStart else Alignment.CenterStart).then(place).padding(start = edge))
            if (state.canScrollForward) RowArrow(Ic.ChevronRight, "More", { turn(1f) }, size, icon, Modifier.align(if (alignTop != null) Alignment.TopEnd else Alignment.CenterEnd).then(place).padding(end = edge))
        }
    }
}

@Composable
private fun RowArrow(ic: Ic, label: String, onClick: () -> Unit, size: Dp, icon: Dp, modifier: Modifier) {
    TileButton(ic, Cinema.Text, label, onClick, modifier, touch = size, circle = size, icon = icon)
}

/**
 * A channel (.chrow): its number in a fixed column so every name starts at the same place,
 * the logo (or its colour), the name, the versions it comes in, and the favourite star.
 */
@Composable
fun ChannelItem(
    ch: ChannelRow,
    onClick: () -> Unit,
    onStar: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
) {
    Pressable(
        onClick = onClick,
        onLongClick = onLongClick,
        modifier = modifier.fillMaxWidth().height(64.dp),
        base = if (selected) Cinema.Line else Color.Transparent,
        look = FocusLook.Fill,
    ) { look ->
        Row(Modifier.fillMaxSize().padding(start = 8.dp, end = 0.dp), verticalAlignment = Alignment.CenterVertically) {
            T(ch.num.toString(), Type.Num, Modifier.width(40.dp), color = look.sub(Cinema.Dim), maxLines = 1)
            Dot(ch.colour, 36.dp, radius = 7.dp, picture = ch.logo, modifier = Modifier.padding(end = 12.dp))
            Column(Modifier.weight(1f)) {
                T(ch.name, Type.Body.copy(fontWeight = W800), color = look.text(), maxLines = 1)
                if (ch.versionsLine.isNotEmpty()) T(ch.versionsLine, Type.Sub, color = look.sub(), maxLines = 1)
            }
            StarButton(ch.fav, onStar, look.focused)
        }
    }
}

/** The favourite star at the end of a channel row. */
@Composable
fun StarButton(on: Boolean, onClick: () -> Unit, onLight: Boolean = false) {
    Pressable(onClick = onClick, modifier = Modifier.size(48.dp), shape = RoundedCornerShape(24.dp), look = FocusLook.Ring, contentAlignment = Alignment.Center) {
        Icon(if (on) Ic.StarOn else Ic.Star, if (on) Cinema.Coral else if (onLight) Cinema.FocusSub else Cinema.Dim, 22.dp)
    }
}

/**
 * A search result or list entry (.res): picture (logo or poster), title, second line and a
 * side note.
 */
@Composable
fun ResultItem(
    title: String,
    sub: String,
    side: String,
    colour: String,
    picture: String,
    poster: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
) {
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier.fillMaxWidth().heightIn(min = 58.dp), look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Dot(colour, 36.dp, height = if (poster) 50.dp else 36.dp, radius = 7.dp, picture = picture)
            Column(Modifier.weight(1f)) {
                T(title, Type.BodyStrong, color = look.text(), maxLines = 1)
                if (sub.isNotEmpty()) T(sub, Type.Sub, color = look.sub(), maxLines = 1)
            }
            if (side.isNotEmpty()) T(side, Type.Small, color = look.sub(), maxLines = 1)
        }
    }
}

/** A plain one-line entry (a suggestion, a recent search). */
@Composable
fun LineItem(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, ic: Ic? = null) {
    Pressable(onClick = onClick, modifier = modifier.fillMaxWidth().heightIn(min = 52.dp), look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (ic != null) Icon(ic, look.sub(Cinema.Dim), 18.dp)
            T(text, Type.BodyStrong, Modifier.weight(1f), color = look.text(), maxLines = 1)
        }
    }
}

/**
 * An episode (.ep): its picture with a progress bar along the bottom, number, title and
 * state ("Watched", "12:34 left", its length).
 */
@Composable
fun EpisodeItem(ep: EpisodeRow, colour: String, picture: String, onClick: () -> Unit, modifier: Modifier = Modifier, playing: Boolean = false) {
    Pressable(onClick = onClick, modifier = modifier.fillMaxWidth().padding(bottom = 4.dp).height(66.dp), base = if (playing) Cinema.On else Cinema.Row, look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(start = 6.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(96.dp).height(54.dp).clip(RoundedCornerShape(5.dp)).background(Cinema.parse(colour))) {
                Picture(picture, Modifier.fillMaxSize())
                if (ep.pct > 0) ProgressBar(ep.pct, Modifier.align(Alignment.BottomStart), height = 3.dp, track = Color(0x8C000000), shape = RoundedCornerShape(0.dp))
            }
            T(ep.num.toString(), Type.Num, Modifier.width(30.dp), color = look.sub(Cinema.Dim), maxLines = 1, align = androidx.compose.ui.text.style.TextAlign.Center)
            T(ep.title, Type.Body.copy(fontWeight = W600), Modifier.weight(1f).padding(end = 8.dp), color = look.text(), maxLines = 1)
            T(ep.state, Type.Small, color = look.sub(), maxLines = 1)
        }
    }
}

/** An option in a sheet or panel (.popt): optional number, title, side note; the chosen one is lit. */
@Composable
fun OptionItem(
    title: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    on: Boolean = false,
    side: String = "",
    num: String = "",
    danger: Boolean = false,
) {
    Pressable(onClick = onClick, modifier = modifier.fillMaxWidth().heightIn(min = 52.dp), base = if (on) Cinema.On else Color.Transparent, look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (num.isNotEmpty()) T(num, Type.Num, Modifier.width(28.dp), color = look.sub(Cinema.Dim), maxLines = 1)
            T(title, Type.BodyStrong, Modifier.weight(1f), color = look.text(if (danger) Cinema.CoralText else Cinema.Text), maxLines = 2)
            if (side.isNotEmpty()) T(side, Type.Small, color = look.sub(), maxLines = 1)
        }
    }
}

/** A Settings row: the name, and its value or what pressing does at the end. */
@Composable
fun SettingItem(title: String, value: String, onClick: (() -> Unit)?, modifier: Modifier = Modifier, valueStrong: Boolean = false, sub: String = "") {
    val content: @Composable (Boolean) -> Unit = { focused ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            androidx.compose.foundation.layout.Column(Modifier.weight(1f)) {
                T(title, Type.Body.copy(fontSize = Type.Row.fontSize, fontWeight = if (onClick != null) W600 else Type.Body.fontWeight), color = if (focused) Cinema.FocusText else if (onClick != null) Cinema.Text else Cinema.Muted, maxLines = 2)
                // a second line under the title (Settings › Matches)
                if (sub.isNotEmpty()) T(sub, Type.Small, Modifier.padding(top = 2.dp), color = if (focused) Cinema.FocusSub else Cinema.Dim, maxLines = 2)
            }
            // the label takes what it needs; the value keeps to the end, at most about half a phone's width
            if (value.isNotEmpty()) Box(Modifier.widthIn(max = 200.dp), contentAlignment = Alignment.CenterEnd) {
                T(value, Type.Small.copy(fontSize = Type.Meta.fontSize, fontWeight = if (valueStrong) W600 else Type.Small.fontWeight), color = if (focused) Cinema.FocusSub else if (valueStrong) Cinema.CoralText else Cinema.Muted, maxLines = 2, align = androidx.compose.ui.text.style.TextAlign.Right)
            }
        }
    }
    if (onClick == null) {
        Box(modifier.fillMaxWidth()) { content(false) }
    } else {
        Pressable(onClick = onClick, modifier = modifier.fillMaxWidth(), look = FocusLook.Fill) { look -> content(look.focused) }
    }
}

/** A Settings section heading (Provider, Playback …). */
@Composable
fun SettingHead(text: String) {
    T(text, Type.Meta.copy(color = Cinema.Dim, fontWeight = W600), Modifier.padding(start = 0.dp, top = 24.dp, bottom = 6.dp), maxLines = 1)
}
