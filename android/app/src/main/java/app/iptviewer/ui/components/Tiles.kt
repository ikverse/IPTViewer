// Poster tiles and the wide Continue watching tile (.tile.poster, .tile.wide).
package app.iptviewer.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import app.iptviewer.ui.W700
import app.iptviewer.ui.W500
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.iptviewer.ui.focus.touchMode
import app.iptviewer.core.ContinueTile
import app.iptviewer.core.RecentChannel
import app.iptviewer.core.Tile
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.focus.ring

/** A row's poster width (.hscroll .tile.poster) and a Continue watching tile's (.tile.wide). */
val PosterWidth = 112.dp
val WideWidth = 192.dp

/** The heart that marks a title in My list, at the poster's top right. */
@Composable
fun HeartBadge(modifier: Modifier = Modifier) {
    Box(modifier.padding(6.dp).size(26.dp).clip(CircleShape).background(Color(0x990B0B0F)), contentAlignment = Alignment.Center) {
        Icon(Ic.HeartOn, Cinema.Coral, 16.dp)
    }
}

/**
 * The PC's tile buttons: always shown with touch (there is no highlight to wait for); with a
 * mouse or keys only on the highlighted tile, as on the PC.
 */
fun tileButtonsShown(touch: Boolean, highlighted: Boolean): Boolean = touch || highlighted

/**
 * A round tile button (the PC's TileButton): dark with a thin light edge, white under the
 * mouse. [touch] is the tappable square (at least 44 dp), [circle] the round you see. A press
 * acts here and never opens the title; the keys never reach it (OK held opens the menu).
 */
@Composable
fun TileButton(ic: Ic, tint: Color, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, touch: Dp = 44.dp, circle: Dp = 30.dp, icon: Dp = 16.dp) {
    val src = remember { MutableInteractionSource() }
    val hovered by src.collectIsHoveredAsState()
    Box(
        modifier.size(touch).focusProperties { canFocus = false }.hoverable(src)
            .clickable(interactionSource = src, indication = null, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(circle).clip(CircleShape).background(if (hovered) Cinema.Text else Color(0xDB14141A))
                .border(1.dp, Color(0x38F4F2EE), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(ic, if (hovered) Cinema.Ground else tint, icon)
        }
    }
}

/** The heart: adds the title to My list, or takes it off (filled coral while it is on). */
@Composable
fun HeartButton(listed: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, touch: Dp = 44.dp, circle: Dp = 30.dp, icon: Dp = 16.dp) =
    TileButton(if (listed) Ic.HeartOn else Ic.Heart, if (listed) Cinema.Coral else Cinema.Text, if (listed) "Remove from my list" else "Add to my list", onClick, modifier, touch, circle, icon)

/**
 * The IMDb rating at a picture's bottom left (not in the mockup, 2026-12-25): a dark badge with a
 * gold star, "IMDb 8.8" and the votes. Plain words: IMDb's logo needs its permission. Nothing
 * without a rating. [size]: the text's size; the rest follows it.
 */
@Composable
fun ImdbBadge(imdb: String, votes: String, modifier: Modifier = Modifier, size: TextUnit = 10.5.sp) {
    if (imdb.isEmpty()) return
    val text = remember(imdb, votes) {
        buildAnnotatedString {
            append("IMDb $imdb")
            withStyle(SpanStyle(color = Cinema.Soft, fontWeight = W500)) { append(" · $votes") }
        }
    }
    val u = with(LocalDensity.current) { size.toDp() }
    Row(modifier.clip(RoundedCornerShape(u * 0.45f)).background(Cinema.Ground).padding(start = u * 0.4f, end = u * 0.5f), verticalAlignment = Alignment.CenterVertically) {
        Icon(Ic.StarOn, Color(0xFFFFC24B), u)
        T(text, Type.Cap.copy(fontSize = size, lineHeight = size * 1.8f, fontWeight = W700, color = Cinema.Text), Modifier.padding(start = u * 0.2f), maxLines = 1)
    }
}

/** The title lettered on a tile that has no picture, when a rating takes the corner [Art] puts it in. */
@Composable
fun BoxScope.TitleAboveBadge(title: String, picture: String, style: TextStyle, pad: Dp, lift: Dp) {
    if (picture.isEmpty()) T(title, style, Modifier.align(Alignment.BottomStart).padding(start = pad, end = pad, bottom = lift), maxLines = 3)
}

/**
 * A movie or series poster with its name and caption under it. Tap opens it; long press (or
 * holding OK) opens the menu with Add to / Remove from my list.
 */
@Composable
fun PosterTile(
    tile: Tile,
    picture: String,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    onHeart: (() -> Unit)? = null,
) {
    val touch = touchMode()
    val (imdb, votes) = badgeOf(tile.id, tile.imdb, tile.votes)
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier, look = FocusLook.Tile, shape = RoundedCornerShape(9.dp)) { look ->
        Column(Modifier.fillMaxWidth()) {
            var art = Modifier.fillMaxWidth().aspectRatio(2f / 3f)
            if (look.focused) art = art.scale(1.05f).ring(Cinema.Text, 3.dp, 3.dp, 9.dp)
            Art(tile.colour, tile.title, picture, art, showTitle = imdb.isEmpty()) {
                if (imdb.isNotEmpty()) TitleAboveBadge(tile.title, picture, Type.ArtTitle, 10.dp, 28.dp)
                ImdbBadge(imdb, votes, Modifier.align(Alignment.BottomStart).padding(4.dp))
                if (onHeart != null && tileButtonsShown(touch, look.focused)) HeartButton(tile.listed, onHeart, Modifier.align(Alignment.TopEnd))
                else if (tile.listed) HeartBadge(Modifier.align(Alignment.TopEnd))
            }
            T(tile.title, Type.CapName, Modifier.padding(top = 6.dp), maxLines = 1)
            T(tile.caption.ifEmpty { " " }, Type.Cap, Modifier.padding(top = 1.dp), maxLines = 1)
        }
    }
}

/** A Continue watching live TV channel as a wide tile: its colour and name (as Live TV's preview), the heart its favourite. */
fun RecentChannel.asTile() = ContinueTile(id, id, name, sub, colour, "", 0.0, fav)

/**
 * A Continue watching tile: the left-off picture, a progress bar along its bottom, name and time
 * left. [live]: a Continue watching live TV channel (not in the mockup): no bar, the LIVE badge
 * before its caption, the heart its favourite.
 */
@Composable
fun WideTile(
    tile: ContinueTile,
    picture: String,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    onHeart: (() -> Unit)? = null,
    onRemove: (() -> Unit)? = null,
    live: Boolean = false,
) {
    val touch = touchMode()
    val (imdb, votes) = badgeOf(tile.id, tile.imdb, tile.votes)
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier.width(WideWidth), look = FocusLook.Tile, shape = RoundedCornerShape(9.dp)) { look ->
        Column(Modifier.fillMaxWidth()) {
            var art = Modifier.fillMaxWidth().height(108.dp)
            if (look.focused) art = art.scale(1.05f).ring(Cinema.Text, 3.dp, 3.dp, 9.dp)
            val lettering = Type.ArtTitle.copy(fontSize = Type.Row.fontSize, lineHeight = Type.Row.lineHeight)
            Art(tile.colour, tile.title, picture, art, titleStyle = lettering, showTitle = imdb.isEmpty()) {
                if (imdb.isNotEmpty()) TitleAboveBadge(tile.title, picture, lettering, 10.dp, 32.dp)
                ImdbBadge(imdb, votes, Modifier.align(Alignment.BottomStart).padding(start = 4.dp, bottom = 8.dp))
                if (!live) ProgressBar(tile.pct, Modifier.align(Alignment.BottomStart), height = 3.dp, track = Color(0x73000000), shape = RoundedCornerShape(0.dp))
                if (onHeart != null && onRemove != null && tileButtonsShown(touch, look.focused)) {
                    // the heart, then the X in the corner (it asks first)
                    Row(Modifier.align(Alignment.TopEnd)) {
                        HeartButton(tile.listed, onHeart)
                        TileButton(Ic.Cross, Cinema.Text, if (live) "Remove from Continue watching live TV" else "Remove from Continue watching", onRemove)
                    }
                } else if (tile.listed) HeartBadge(Modifier.align(Alignment.TopEnd))
            }
            T(tile.title, Type.CapName, Modifier.padding(top = 6.dp), maxLines = 1)
            if (live) {
                Row(Modifier.padding(top = 1.dp), verticalAlignment = Alignment.CenterVertically) {
                    LiveBadge("LIVE")
                    T(tile.sub, Type.Cap, maxLines = 1)
                }
            } else T(tile.sub, Type.Cap, Modifier.padding(top = 1.dp), maxLines = 1)
        }
    }
}
