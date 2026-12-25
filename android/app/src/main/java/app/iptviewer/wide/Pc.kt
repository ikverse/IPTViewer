// The PC's pieces for the wide layout, in PC pixels (see PcStage): its text sizes, the top
// bar (logo; Search, Home, Live TV, Movies, Series with the coral line; clock; refresh;
// profile), the big buttons, the tiles with their heart and X, and the rows of tiles.
// Sizes are those of android/app/build/wide-preview/index.html and the PC's own screens.
package app.iptviewer.wide

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.core.ContinueTile
import app.iptviewer.core.Tile
import app.iptviewer.nav.Route
import app.iptviewer.nav.Tab
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Fonts
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.W400
import app.iptviewer.ui.W500
import app.iptviewer.ui.W600
import app.iptviewer.ui.W700
import app.iptviewer.ui.W800
import app.iptviewer.ui.components.Art
import app.iptviewer.ui.components.HeartBadge
import app.iptviewer.ui.components.HeartButton
import app.iptviewer.ui.components.HoverArrows
import app.iptviewer.ui.components.ImdbBadge
import app.iptviewer.ui.components.ProfileCircle
import app.iptviewer.ui.components.RefreshCircle
import app.iptviewer.ui.components.TileButton
import app.iptviewer.ui.components.TitleAboveBadge
import app.iptviewer.ui.components.badgeOf
import app.iptviewer.ui.components.tileButtonsShown
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.focus.ring
import app.iptviewer.ui.focus.touchMode
import app.iptviewer.ui.layout.LocalStage
import kotlinx.coroutines.delay
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** The PC's text styles (sp = PC px inside a stage). */
object Pc {
    private fun s(size: Int, line: Int, weight: FontWeight = W400, color: Color = Cinema.Text) =
        TextStyle(fontFamily = Fonts.Manrope, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, color = color)

    val Body = s(24, 32)
    val Nav = s(24, 32, W500, Cinema.Muted)
    val Kicker = s(24, 32, W600, Cinema.CoralText)
    val Meta = s(24, 32, color = Cinema.Soft)
    val Hint = s(20, 28, color = Cinema.Dim)
    val Button = s(24, 32, W600)
    val ButtonStrong = s(24, 32, W800, Cinema.OnCoral)
    val H1 = s(44, 64, W800)
    val Hero = s(64, 87, W800)
    val H2 = s(26, 34, W700)
    val Cap = s(21, 29, color = Cinema.Muted)
    val CapName = s(21, 29, W500)
    val Title = s(72, 90, W800)
    val From = s(20, 28, color = Cinema.Dim)
    val Row = s(24, 32, W500)
    val Side = s(20, 28, color = Cinema.Muted)
    val Small = s(18, 26, color = Cinema.Dim)
    val Head = s(22, 32, W500, Cinema.Dim)
    val Channel = s(22, 30, W800)
    val Num = s(20, 28, color = Cinema.Dim)
    val Field = s(30, 40, W500)
    val Paragraph = s(24, 34, color = Cinema.Muted)
}

/** The wordmark at the PC's size: IPT bold, the coral V and "iewer" in 500. */
@Composable
fun PcLogo(size: Int = 30, modifier: Modifier = Modifier) {
    val text = buildAnnotatedString {
        withStyle(SpanStyle(fontWeight = W800)) { append("IPT") }
        withStyle(SpanStyle(fontWeight = W500, color = Cinema.Coral)) { append("V") }
        withStyle(SpanStyle(fontWeight = W500)) { append("iewer") }
    }
    T(text, Pc.Body.copy(fontSize = size.sp, lineHeight = (size * 1.3f).sp, letterSpacing = (-0.02).em), modifier, maxLines = 1)
}

/** The tap target's height at this zoom: the PC's 67 px, or more where 67 px would be under 44 dp. */
@Composable
fun tap(): Dp = LocalStage.current.tap.dp

/** The big button (.cta): 67 high, 32 at the sides, glass or coral (Play, Resume: coral at rest). */
@Composable
fun PcCta(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, primary: Boolean = false, ic: Ic? = null, focusRequester: FocusRequester? = null) {
    Pressable(
        onClick = onClick,
        modifier = modifier.height(tap()),
        shape = RoundedCornerShape(10.dp),
        base = if (primary) Cinema.Coral else Cinema.Glass,
        look = FocusLook.Cta,
        focusRequester = focusRequester,
    ) { look ->
        val c = if (look.focused) Cinema.FocusText else if (primary) Cinema.OnCoral else Cinema.Text
        Row(Modifier.fillMaxHeight().padding(horizontal = 32.dp), verticalAlignment = Alignment.CenterVertically) {
            if (ic != null) {
                Icon(ic, c, 22.dp)
                Spacer(Modifier.width(14.dp))
            }
            T(text, if (primary) Pc.ButtonStrong else Pc.Button, color = c, maxLines = 1)
        }
    }
}

/** The player's slim Back (glass, arrow and "Back"), at the PC's size: the detail page's way back. */
@Composable
fun PcBack(onClick: () -> Unit, modifier: Modifier = Modifier, focusRequester: FocusRequester? = null) {
    Pressable(onClick = onClick, modifier = modifier.height(tap()), shape = RoundedCornerShape(10.dp), base = Cinema.Glass, look = FocusLook.Fill, focusRequester = focusRequester) { look ->
        Row(Modifier.fillMaxHeight().padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Ic.Back, look.text(), 24.dp)
            Spacer(Modifier.width(12.dp))
            T("Back", Pc.Button, color = look.text(), maxLines = 1)
        }
    }
}

// ------------------------------------------------------------------ top bar

/** The clock's words: "Fri 18 Dec · 21:04", or "21:04" alone on a narrow window. */
fun clockText(millis: Long, timeOnly: Boolean): String {
    val d = Date(millis)
    val time = SimpleDateFormat("HH:mm", Locale.UK).format(d)
    return if (timeOnly) time else SimpleDateFormat("EEE d MMM", Locale.UK).format(d) + " · " + time
}

/** Pictures set the clock so they come out the same each time. */
val LocalClock = androidx.compose.runtime.staticCompositionLocalOf<Long?> { null }

@Composable
private fun Clock() {
    val fixed = LocalClock.current
    var now by remember { mutableLongStateOf(fixed ?: System.currentTimeMillis()) }
    if (fixed == null) LaunchedEffect(Unit) {
        while (true) {
            now = System.currentTimeMillis()
            delay(60_000L - now % 60_000L)
        }
    }
    T(clockText(now, LocalStage.current.timeOnly), Pc.Body.copy(color = Cinema.Muted), Modifier.padding(end = 24.dp), maxLines = 1)
}

/** One place in the top bar (.navb): 67 high, the coral line under the one you are on. */
@Composable
private fun NavItem(label: String, on: Boolean, onClick: () -> Unit, ic: Ic? = null) {
    Pressable(onClick = onClick, modifier = Modifier.height(tap()).padding(end = 8.dp), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill) { look ->
        Box(Modifier.fillMaxHeight()) {
            Row(Modifier.fillMaxHeight().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                val c = look.text(if (on) Cinema.Text else Cinema.Muted)
                if (ic != null) {
                    Icon(ic, c, 22.dp)
                    Spacer(Modifier.width(12.dp))
                }
                T(label, Pc.Nav, color = c, maxLines = 1)
            }
            if (on && !look.focused) Box(Modifier.matchParentSize().padding(bottom = 6.dp), contentAlignment = Alignment.BottomStart) {
                Box(Modifier.fillMaxWidth().height(3.dp).background(Cinema.Coral))
            }
        }
    }
}

/**
 * The PC's top bar, 96 high, on every screen but the player and the sign-in screens. [solid]:
 * on the ground colour (lists that scroll under it); else a fade over the picture (Home, a
 * title's page).
 */
@Composable
fun PcTopBar(app: AppState, route: Route, solid: Boolean, modifier: Modifier = Modifier) {
    val m = LocalStage.current.margin
    val open by app.services.openProvider.collectAsState()
    val refresh by app.services.refreshState.collectAsState()
    val bg = if (solid) Modifier.background(Cinema.Ground) else Modifier.background(Brush.verticalGradient(listOf(Color(0xF20B0B0F), Color(0x000B0B0F))))
    Row(modifier.fillMaxWidth().height(96.dp).then(bg).padding(horizontal = m.dp), verticalAlignment = Alignment.CenterVertically) {
        PcLogo(modifier = Modifier.padding(end = 52.dp))
        NavItem("Search", route == Route.Search, { if (route != Route.Search) app.nav.go(Route.Search) }, Ic.Search)
        for (t in Tab.entries) NavItem(t.label, route.tab == t, { app.nav.tab(t) })
        Spacer(Modifier.weight(1f))
        Clock()
        RefreshCircle(refresh, { app.services.refresh() }, box = tap(), circle = 56.dp, icon = 26.dp, fill = Cinema.Track)
        Spacer(Modifier.width(4.dp))
        ProfileCircle(open?.name ?: "", { app.profileOpen = true }, box = tap(), circle = 56.dp, letter = 24.sp, fill = Cinema.Track)
    }
}

/** The profile menu under the profile circle (PC: 360 wide, 64 high rows). */
@Composable
fun PcProfileMenu(items: List<Pair<String, () -> Unit>>, onDismiss: () -> Unit) {
    val m = LocalStage.current.margin
    val first = remember { FocusRequester() }
    Box(Modifier.fillMaxSize().then(Modifier.blockTaps(onDismiss))) {
        Column(
            Modifier.align(Alignment.TopEnd).padding(top = 88.dp, end = m.dp).width(360.dp)
                .background(Cinema.Surface, RoundedCornerShape(12.dp)).then(Modifier.blockTaps {}).padding(10.dp),
        ) {
            items.forEachIndexed { i, (label, act) ->
                Pressable(onClick = act, modifier = Modifier.fillMaxWidth().height(maxOf(64.dp, tap())), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill, focusRequester = if (i == 0) first else null) { look ->
                    Box(Modifier.fillMaxSize().padding(horizontal = 18.dp), contentAlignment = Alignment.CenterStart) {
                        T(label, Pc.Row, color = look.text(), maxLines = 1)
                    }
                }
            }
        }
    }
    app.iptviewer.ui.focus.FocusFirst(first)
}

/** Swallows taps so they do not reach what is behind. */
@Composable
fun Modifier.blockTaps(onTap: () -> Unit): Modifier {
    val src = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    return this.clickable(interactionSource = src, indication = null, onClick = onTap)
}

// ------------------------------------------------------------------ tiles

/** The heart and X at the PC's size: 44 seen, at least 44 dp to tap. */
@Composable
private fun PcHeart(listed: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) =
    HeartButton(listed, onClick, modifier, touch = tap(), circle = 44.dp, icon = 22.dp)

/**
 * A poster tile (.tile.poster) [width] wide: 2:3 art, name and caption under it. Highlighted
 * (keys or mouse): a little bigger with the white ring, and the heart in its corner.
 */
@Composable
fun PcPosterTile(tile: Tile, picture: String, width: Dp, onClick: () -> Unit, onLongClick: () -> Unit, onHeart: () -> Unit, modifier: Modifier = Modifier) {
    val touch = touchMode()
    val (imdb, votes) = badgeOf(tile.id, tile.imdb, tile.votes)
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier.width(width), look = FocusLook.Tile, shape = RoundedCornerShape(10.dp)) { look ->
        Column(Modifier.fillMaxWidth()) {
            var art = Modifier.fillMaxWidth().aspectRatio(2f / 3f)
            if (look.focused) art = art.scale(1.05f).ring(Cinema.Text, 4.dp, 4.dp, 10.dp)
            val lettering = Pc.Body.copy(fontSize = 26.sp, lineHeight = 32.sp, fontWeight = W800)
            Art(tile.colour, tile.title, picture, art, shape = RoundedCornerShape(8.dp), titleStyle = lettering, pad = 16.dp, showTitle = imdb.isEmpty()) {
                if (imdb.isNotEmpty()) TitleAboveBadge(tile.title, picture, lettering, 16.dp, 44.dp)
                ImdbBadge(imdb, votes, Modifier.align(Alignment.BottomStart).padding(8.dp), size = 16.sp)
                if (tileButtonsShown(touch, look.focused)) PcHeart(tile.listed, onHeart, Modifier.align(Alignment.TopEnd).padding(4.dp))
                else if (tile.listed) HeartBadge(Modifier.align(Alignment.TopEnd).scale(1.4f))
            }
            T(tile.title, Pc.CapName, Modifier.padding(top = 12.dp), color = Cinema.Text, maxLines = 1)
            T(tile.caption.ifEmpty { " " }, Pc.Cap, Modifier.padding(top = 2.dp), color = if (look.focused) Cinema.Text else Cinema.Muted, maxLines = 1)
        }
    }
}

/**
 * A Continue watching tile (.tile.wide): the left-off picture, the 6 px bar, the heart and the X.
 * [live]: a Continue watching live TV channel (not in the mockup, as on the PC): no bar, the LIVE
 * badge before its caption, the heart its favourite.
 */
@Composable
fun PcWideTile(tile: ContinueTile, picture: String, width: Dp, onClick: () -> Unit, onLongClick: () -> Unit, onHeart: () -> Unit, onRemove: () -> Unit, modifier: Modifier = Modifier, live: Boolean = false) {
    val touch = touchMode()
    val (imdb, votes) = badgeOf(tile.id, tile.imdb, tile.votes)
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier.width(width), look = FocusLook.Tile, shape = RoundedCornerShape(10.dp)) { look ->
        Column(Modifier.fillMaxWidth()) {
            var art = Modifier.fillMaxWidth().aspectRatio(1f / 0.54f)
            if (look.focused) art = art.scale(1.05f).ring(Cinema.Text, 4.dp, 4.dp, 10.dp)
            val lettering = Pc.Body.copy(fontSize = 30.sp, lineHeight = 34.sp, fontWeight = W800)
            Art(tile.colour, tile.title, picture, art, shape = RoundedCornerShape(8.dp), titleStyle = lettering, pad = 18.dp, showTitle = imdb.isEmpty()) {
                if (imdb.isNotEmpty()) TitleAboveBadge(tile.title, picture, lettering, 18.dp, 52.dp)
                ImdbBadge(imdb, votes, Modifier.align(Alignment.BottomStart).padding(start = 8.dp, bottom = 14.dp), size = 16.sp)
                if (!live) {
                    Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(6.dp).background(Color(0x73000000))) {
                        Box(Modifier.fillMaxWidth((tile.pct / 100.0).coerceIn(0.0, 1.0).toFloat()).fillMaxHeight().background(Cinema.Coral))
                    }
                }
                if (tileButtonsShown(touch, look.focused)) {
                    Row(Modifier.align(Alignment.TopEnd).padding(4.dp)) {
                        PcHeart(tile.listed, onHeart)
                        TileButton(Ic.Cross, Cinema.Text, if (live) "Remove from Continue watching live TV" else "Remove from Continue watching", onRemove, touch = tap(), circle = 44.dp, icon = 22.dp)
                    }
                } else if (tile.listed) HeartBadge(Modifier.align(Alignment.TopEnd).scale(1.4f))
            }
            T(tile.title, Pc.CapName, Modifier.padding(top = 12.dp), color = Cinema.Text, maxLines = 1)
            val subColour = if (look.focused) Cinema.Text else Cinema.Muted
            if (live) {
                Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    app.iptviewer.ui.components.LiveBadge("LIVE")
                    T(tile.sub, Pc.Cap, color = subColour, maxLines = 1)
                }
            } else T(tile.sub, Pc.Cap, Modifier.padding(top = 2.dp), color = subColour, maxLines = 1)
        }
    }
}

/**
 * A row of tiles (.hrow): the heading, then tiles of at least [minPx] filling the row's width
 * (as many as fit, 24 apart), scrolling sideways; with a mouse, arrows at its ends.
 */
@Composable
fun PcTileRow(title: String, minPx: Float, content: LazyListScope.(Dp) -> Unit) {
    val st = LocalStage.current
    val (_, w) = app.iptviewer.ui.layout.Stage.fill(st.width - 2 * st.margin, minPx, 24f)
    Column(Modifier.fillMaxWidth().padding(bottom = 40.dp)) {
        T(title, Pc.H2, Modifier.padding(start = st.margin.dp, end = st.margin.dp, bottom = 20.dp), maxLines = 1)
        val state = rememberLazyListState()
        HoverArrows(state, size = tap(), icon = 30.dp, edge = (st.margin / 4).dp, alignTop = (w * (if (minPx > 300f) 0.54f else 1.5f) / 2f - st.tap / 2f).dp) {
            LazyRow(
                state = state,
                contentPadding = PaddingValues(horizontal = st.margin.dp),
                horizontalArrangement = Arrangement.spacedBy(24.dp),
                modifier = Modifier.fillMaxWidth().heightIn(min = 1.dp),
            ) { content(w.dp) }
        }
    }
}

/** A heading with its small count beside it: "Movies  32 of 32". */
@Composable
fun PcHeading(title: String, count: String, modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.Bottom) {
        T(title, Pc.H1, maxLines = 1)
        if (count.isNotEmpty()) T(count, Pc.Body.copy(fontSize = 22.sp, lineHeight = 30.sp, color = Cinema.Dim), Modifier.padding(start = 18.dp, bottom = 12.dp), maxLines = 1)
    }
}

/** The empty-state words at the PC's size. */
@Composable
fun PcEmpty(text: String, modifier: Modifier = Modifier) {
    T(text, Pc.Paragraph, modifier.padding(top = 40.dp))
}
