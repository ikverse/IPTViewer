// Live TV in the wide layout, as the PC has it: the categories with their counts and, under
// them, the Filter list (Country, Genre, Quality …) whose values open in a panel at the end
// edge; the channels with their numbers and stars; and from 1000 dp wide the preview of the
// chosen channel. With the preview a tap chooses a channel and a second tap (or a tap on the
// preview) plays it; a mouse or the keys choose by pointing. Without it a tap plays at once.
package app.iptviewer.wide

import androidx.compose.runtime.LaunchedEffect
import app.iptviewer.screens.keepFocus
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.ChannelMenu
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.FacetValue
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.LiveCategory
import app.iptviewer.core.MatchesView
import app.iptviewer.screens.WideMatches
import app.iptviewer.screens.liveLabel
import app.iptviewer.state.FilterRowState
import app.iptviewer.state.Paged
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.W600
import app.iptviewer.ui.W800
import app.iptviewer.ui.components.Art
import app.iptviewer.ui.components.Picture
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.LocalMouse
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.focus.touchMode
import app.iptviewer.ui.layout.LocalStage

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun WideLive(
    app: AppState,
    fs: FilterRowState,
    cats: List<LiveCategory>,
    filters: List<FilterInfo>,
    values: List<FacetValue>,
    paged: Paged<ChannelRow>,
    list: LazyListState,
    cat: String,
    /** Live TV › Matches while Settings › Matches is on */
    matches: MatchesView? = null,
) {
    val st = LocalStage.current
    val m = st.margin
    var chosen by rememberSaveable(cat) { mutableStateOf<String?>(null) }
    // after a refresh the preview stays on its channel
    val seen = remember { intArrayOf(app.lists) }
    LaunchedEffect(app.lists) {
        if (seen[0] != app.lists) chosen = chosen?.let { app.nowAt(it) }
        seen[0] = app.lists
    }
    val shownId = chosen ?: paged.items.firstOrNull()?.id
    val shown = paged.items.firstOrNull { it.id == shownId }
    // the keys: Right from a channel's star onto the picture, Down onto the qualities
    val pictureFocus = remember { FocusRequester() }
    val qualityFocus = remember { FocusRequester() }
    val toPicture = st.preview && shown != null
    Box(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxSize().padding(start = m.dp, end = m.dp, top = 120.dp)) {
            // the categories, then the Filter list
            LazyColumn(Modifier.width(if (st.narrow) 330.dp else 360.dp).fillMaxHeight(), contentPadding = PaddingValues(bottom = 32.dp)) {
                if (matches != null) item("c:Matches") { SideRow("Matches", liveLabel(matches), cat == "Matches", dot = matches.live > 0) { app.liveCategory = "Matches" } }
                items(cats, key = { "c:" + it.name }) { c -> SideRow(c.name, c.count.toString(), c.name == cat) { app.liveCategory = c.name } }
                if (filters.isNotEmpty()) {
                    item("fh") { T("Filter", Pc.Hint.copy(fontSize = 20.sp), Modifier.height(67.dp).padding(start = 18.dp, top = 26.dp), maxLines = 1) }
                    items(filters, key = { "f:" + it.facet }) { f -> SideRow(f.facet, if (f.value == null) "All" else f.shown, fs.open == f.facet) { fs.press(f.facet) } }
                    if (fs.chosen.isNotEmpty()) item("fc") { SideRow("Clear filters", "", false) { fs.clear() } }
                }
            }
            Box(Modifier.width(40.dp))
            // Matches: the filters and the cards in place of the channels and the preview
            if (matches != null && cat == "Matches") {
                Box(Modifier.weight(1f).fillMaxHeight()) { WideMatches(app, matches) }
                return@Row
            }
            // the channels
            Box(Modifier.weight(1f).fillMaxHeight()) {
                if (paged.total == 0) {
                    PcEmpty(
                        if (cat == "Favourites" && fs.chosen.isEmpty()) "No favourite channels yet. Open All and press the star beside a channel."
                        else "No channels match these filters.",
                    )
                } else {
                    val touch = touchMode()
                    LazyColumn(state = list, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 32.dp)) {
                        itemsIndexed(paged.items, key = { _, c -> c.id }) { _, c ->
                            val play = { app.playChannel(c.id, 0, cat) }
                            ChannelLine(
                                app, c, on = st.preview && c.id == shownId,
                                onClick = { if (!st.preview || (c.id == shownId && touch) || !touch) play() else chosen = c.id },
                                onPoint = { if (st.preview) chosen = c.id },
                                onStar = { app.toggleFavourite(c.id, !c.fav) },
                                toRight = if (toPicture) pictureFocus else null,
                                onLongClick = { app.channelMenu = ChannelMenu(c.id, c.name, c.versions.map { it.label }, c.fav, cat) },
                            )
                        }
                    }
                }
            }
            // the preview of the chosen channel
            if (st.preview && shown != null) {
                Column(Modifier.padding(start = 40.dp).width(640.dp)) {
                    val hasVersions = shown.versions.isNotEmpty()
                    Pressable(
                        onClick = { app.playChannel(shown.id, 0, cat) },
                        modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f).focusProperties { if (hasVersions) down = qualityFocus },
                        focusRequester = pictureFocus, shape = RoundedCornerShape(10.dp), look = FocusLook.Tile) {
                        Art(shown.colour, shown.name, "", Modifier.fillMaxSize(), shape = RoundedCornerShape(10.dp), titleStyle = Pc.Body.copy(fontSize = 48.sp, lineHeight = 60.sp, fontWeight = W800), pad = 28.dp) {
                            if (shown.logo.isNotEmpty()) Picture(shown.logo, Modifier.align(Alignment.Center).size(220.dp), fit = true)
                        }
                    }
                    // the channel's number and category, then its real qualities: the picture plays
                    // the default (the best, first); a quality plays that one
                    val line = listOf(shown.num.toString(), cat.takeIf { it != "All" && it != "Favourites" } ?: "").filter { it.isNotEmpty() }.joinToString(" · ")
                    T(line, Pc.Meta, Modifier.padding(top = 22.dp), maxLines = 1)
                    var pointed by remember(shown.id) { mutableStateOf<String?>(null) }
                    val versions = shown.versions.map { it.label }
                    if (versions.isNotEmpty()) {
                        T("Quality", Pc.Hint, Modifier.padding(top = 30.dp), maxLines = 1)
                        FlowRow(Modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            versions.forEachIndexed { i, label ->
                                QualityButton(
                                    label, default = i == 0,
                                    focus = if (i == 0) qualityFocus else null, up = pictureFocus,
                                    onClick = { app.playChannel(shown.id, i, cat) },
                                    onPoint = { on -> pointed = if (on) label else pointed.takeIf { it != label } },
                                )
                            }
                        }
                    }
                    val playsIn = pointed ?: versions.firstOrNull()
                    val hint = when {
                        !touchMode() && !LocalMouse.current -> if (playsIn != null) "OK to watch in $playsIn · Back to return" else "OK to watch · Back to return"
                        playsIn == null -> if (LocalMouse.current) "Click to watch" else "Tap to watch"
                        else -> (if (LocalMouse.current) "Click" else "Tap") + " the picture to watch in ${versions.first()}, or pick a quality"
                    }
                    T(hint, Pc.Hint, Modifier.padding(top = 26.dp), maxLines = 2)
                }
            }
        }
        // a filter's values: the panel at the end edge, as on the PC
        val facet = fs.open
        if (facet != null) {
            Box(Modifier.fillMaxSize().background(Color(0x66000000)).blockTaps { fs.close() })
            Column(
                Modifier.align(Alignment.CenterEnd).width(560.dp).fillMaxHeight().background(Cinema.Surface).blockTaps { }
                    .verticalScroll(rememberScrollState()).padding(start = 32.dp, end = 32.dp, top = 52.dp, bottom = 32.dp),
            ) {
                T(facet, Pc.Head, Modifier.padding(bottom = 10.dp), maxLines = 1)
                val cur = fs.chosen[facet]
                PanelRow("All", "", cur == null) { fs.choose(facet, null) }
                for (v in values) PanelRow(FilterRowState.valueLabel(v.value, v.label), v.count.toString(), cur == v.value) { fs.choose(facet, v.value) }
            }
        }
    }
}

/**
 * One quality of the previewed channel: 56 high, on the surface colour; the default one says
 * so and has a thin outline. Highlighted like every other button (white).
 */
@Composable
private fun QualityButton(label: String, default: Boolean, focus: FocusRequester?, up: FocusRequester, onClick: () -> Unit, onPoint: (Boolean) -> Unit) {
    val shape = RoundedCornerShape(9.dp)
    var m = Modifier.height(56.dp).focusProperties { this.up = up }.onFocusChanged { onPoint(it.isFocused) }
    if (default) m = m.border(1.5.dp, Color(0xFF3A3A44), shape)
    Pressable(onClick = onClick, modifier = m, focusRequester = focus, shape = shape, base = Cinema.Surface, look = FocusLook.Fill, contentAlignment = Alignment.Center) { look ->
        if (look.focused) androidx.compose.runtime.LaunchedEffect(Unit) { onPoint(true) }
        Row(Modifier.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            T(label, Pc.Body.copy(fontSize = 22.sp, lineHeight = 30.sp, fontWeight = W600), color = look.text(), maxLines = 1)
            if (default) T("Default", Pc.Hint.copy(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = W600), Modifier.padding(start = 10.dp), color = look.sub(Cinema.Dim), maxLines = 1)
        }
    }
}

/** A category or filter (.cat): 67 high, the chosen one on a lighter ground. */
@Composable
private fun SideRow(name: String, side: String, on: Boolean, dot: Boolean = false, onClick: () -> Unit) {
    Pressable(onClick = onClick, modifier = Modifier.fillMaxWidth().height(tap()), shape = RoundedCornerShape(8.dp), base = if (on) Cinema.Line else Color.Transparent, look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            T(name, Pc.Nav, Modifier.weight(1f), color = look.text(if (on) Cinema.Text else Cinema.Muted), maxLines = 1)
            if (dot) Box(Modifier.padding(start = 12.dp).size(10.dp).background(Cinema.LiveRed, RoundedCornerShape(5.dp)))
            if (side.isNotEmpty()) T(side, Pc.Small, Modifier.padding(start = 12.dp), color = look.sub(Cinema.Dim), maxLines = 1)
        }
    }
}

/** A value in the filter panel: 76 high; the chosen one lit. */
@Composable
private fun PanelRow(name: String, side: String, on: Boolean, onClick: () -> Unit) {
    Pressable(onClick = onClick, modifier = Modifier.fillMaxWidth().height(76.dp), shape = RoundedCornerShape(8.dp), base = if (on) Cinema.On else Color.Transparent, look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            T(name, Pc.Row.copy(fontSize = 26.sp, lineHeight = 34.sp), Modifier.weight(1f), color = look.text(), maxLines = 1)
            if (side.isNotEmpty()) T(side, Pc.Num, color = look.sub(Cinema.Dim), maxLines = 1)
        }
    }
}

/** A channel (.chrow): 88 high, number, colour square, name in 800; the star beside it. */
@Composable
private fun ChannelLine(app: AppState, c: ChannelRow, on: Boolean, onClick: () -> Unit, onPoint: () -> Unit, onStar: () -> Unit, toRight: FocusRequester?, onLongClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(88.dp), verticalAlignment = Alignment.CenterVertically) {
        Pressable(
            onClick = onClick, onLongClick = onLongClick,
            modifier = Modifier.keepFocus(app, "live", c.id).weight(1f).height(88.dp).onFocusChanged { if (it.isFocused) onPoint() },
            shape = RoundedCornerShape(8.dp), base = if (on) Cinema.Line else Color.Transparent, look = FocusLook.Fill,
        ) { look ->
            if (look.focused) androidx.compose.runtime.LaunchedEffect(Unit) { onPoint() }
            Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                T(c.num.toString(), Pc.Num, Modifier.width(72.dp), color = look.sub(Cinema.Dim), maxLines = 1)
                Box(Modifier.padding(end = 12.dp).size(12.dp).background(Cinema.parse(c.colour), RoundedCornerShape(3.dp)))
                T(c.name, Pc.Channel, Modifier.weight(1f), color = look.text(), maxLines = 1)
            }
        }
        Pressable(onClick = onStar, modifier = Modifier.padding(start = 12.dp).size(tap()).focusProperties { if (toRight != null) right = toRight }, shape = RoundedCornerShape(8.dp), look = FocusLook.Fill, contentAlignment = Alignment.Center) { look ->
            Icon(if (c.fav) Ic.StarOn else Ic.Star, if (look.focused) Cinema.Ground else if (c.fav) Cinema.Coral else Cinema.Dim, 30.dp)
        }
    }
}
