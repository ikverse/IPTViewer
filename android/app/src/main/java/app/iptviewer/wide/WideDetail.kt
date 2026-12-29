// A movie's or series' page in the wide layout, as the PC has it: the title's colour behind
// everything; on the left Back (the player's slim Back, not on the PC: touch has no Back key on
// screen otherwise), the poster, the words, Play or Resume (coral) and Add to my list, where
// the provider lists it; on the right the seasons and episodes, or "More …". A window taller
// than wide stacks them: the poster beside the title, the episodes under.
package app.iptviewer.wide

import app.iptviewer.screens.keepFocus
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.TileMenu
import app.iptviewer.core.Detail
import app.iptviewer.core.EpisodeRow
import app.iptviewer.core.TitleKind
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.T
import app.iptviewer.ui.components.Art
import app.iptviewer.ui.components.Edge
import app.iptviewer.ui.components.Picture
import app.iptviewer.ui.components.edgeBar
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalStage

@Composable
fun WideDetail(app: AppState, d: Detail, playFocus: FocusRequester, onSeason: (Int) -> Unit) {
    val st = LocalStage.current
    val m = st.margin
    Box(Modifier.fillMaxSize()) {
        // .dart: the colour, a soft circle, darker on the left where the words are
        val c = Cinema.parse(d.colour)
        Box(Modifier.fillMaxSize().background(c))
        Canvas(Modifier.fillMaxSize()) { drawCircle(Color(0x0DFFFFFF), 550.dp.toPx(), Offset(size.width - 350.dp.toPx(), 250.dp.toPx())) }
        Box(Modifier.fillMaxSize().background(Brush.horizontalGradient(0f to Color(0xF20B0B0F), 0.35f to Color(0xF20B0B0F), 1f to Color(0x9E0B0B0F))))
        if (st.portrait) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = m.dp, end = m.dp, top = 112.dp, bottom = 40.dp)) {
                item("info") {
                    Column {
                        PcBack({ app.back() })
                        Row(Modifier.padding(top = 20.dp)) {
                            Poster(app, d)
                            Column(Modifier.padding(start = 40.dp)) { Words(d) }
                        }
                        Buttons(app, d, playFocus, top = 32.dp)
                        From(d)
                    }
                }
                item("gap") { Spacer(Modifier.height(26.dp)) }
                rest(app, d, onSeason)
            }
        } else {
            Row(Modifier.fillMaxSize().padding(start = m.dp, end = m.dp, top = 112.dp)) {
                Column(Modifier.fillMaxWidth(0.45f).fillMaxHeight().verticalScroll(rememberScrollState()).padding(end = 60.dp, bottom = 40.dp)) {
                    PcBack({ app.back() })
                    Box(Modifier.padding(top = 20.dp, bottom = 26.dp)) { Poster(app, d) }
                    Words(d)
                    Buttons(app, d, playFocus, top = 32.dp)
                    From(d)
                }
                LazyColumn(Modifier.weight(1f).fillMaxHeight(), contentPadding = PaddingValues(top = if (d.kind == TitleKind.SERIES) 18.dp else 74.dp, bottom = 40.dp)) {
                    rest(app, d, onSeason)
                }
            }
        }
    }
}

@Composable
private fun Poster(app: AppState, d: Detail) {
    Art(d.colour, d.title, app.picture(d.id, d.poster), Modifier.size(184.dp, 276.dp), shape = RoundedCornerShape(10.dp), titleStyle = Pc.H2, pad = 14.dp)
}

@Composable
private fun Words(d: Detail) {
    T(d.kicker, Pc.Kicker, maxLines = 1)
    T(d.title, Pc.Title, Modifier.padding(top = 6.dp, bottom = 10.dp), maxLines = 2)
    if (d.meta.isNotEmpty()) T(d.meta, Pc.Meta, maxLines = 2)
    if (d.tagline.isNotEmpty()) T(d.tagline, Pc.Meta, Modifier.padding(top = 12.dp), maxLines = 2)
}

@Composable
private fun Buttons(app: AppState, d: Detail, playFocus: FocusRequester, top: androidx.compose.ui.unit.Dp) {
    FlowRow(Modifier.padding(top = top, bottom = 26.dp), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        PcCta(d.play.label, { if (d.kind == TitleKind.SERIES) app.playEpisode(d.play.key) else app.playMovie(d.id) }, primary = true, ic = Ic.Play, focusRequester = playFocus)
        PcCta(d.listLabel, { app.toggleList(d.id, !d.listed) })
    }
}

@Composable
private fun From(d: Detail) {
    if (d.fromCategories.isNotEmpty()) T(d.fromCategories, Pc.From, maxLines = 1)
    if (d.fromListed.isNotEmpty()) T(d.fromListed, Pc.From, Modifier.padding(top = 14.dp), maxLines = 1)
}

private fun LazyListScope.rest(app: AppState, d: Detail, onSeason: (Int) -> Unit) {
    if (d.kind == TitleKind.SERIES) {
        if (d.seasons.isNotEmpty()) item("seasons") {
            Row(Modifier.fillMaxWidth().padding(bottom = 14.dp).horizontalScroll(rememberScrollState())) {
                d.seasons.forEachIndexed { i, s ->
                    val on = i + 1 == d.season
                    Pressable(onClick = { onSeason(i + 1) }, modifier = Modifier.height(tap()).edgeBar(on, Edge.BOTTOM), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill, contentAlignment = Alignment.Center) { look ->
                        T(s, Pc.Nav, Modifier.padding(horizontal = 18.dp), color = look.text(if (on) Cinema.Text else Cinema.Muted), maxLines = 1)
                    }
                }
            }
        }
        items(d.episodes, key = { it.key }) { ep -> Episode(ep, d.colour, app.services.leftOff(ep.key) ?: ep.picture, Modifier.keepFocus(app, "ep", ep.key)) { app.playEpisode(ep.key) } }
        if (d.seasons.isEmpty()) item("wait") { PcEmpty("The episode list has not arrived yet.") }
    } else if (d.more.isNotEmpty()) {
        item("more") {
            Column {
                T(d.moreTitle, Pc.H2, Modifier.padding(bottom = 20.dp), maxLines = 1)
                val state = rememberLazyListState()
                LazyRow(state = state, horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    items(d.more, key = { it.id }) { t ->
                        PcPosterTile(t, app.picture(t.id, t.poster), 197.dp, { app.open(t) }, { app.tileMenu = TileMenu(t.id, t.title, t.listed) }, { app.heart(t.id, t.listed) }, Modifier.keepFocus(app, "more", t.id))
                    }
                }
            }
        }
    }
}

/** An episode (.ep): 97 high on dark glass, the left-off picture with its bar, number, title, state. */
@Composable
private fun Episode(ep: EpisodeRow, colour: String, picture: String, modifier: Modifier, onClick: () -> Unit) {
    Pressable(onClick = onClick, modifier = modifier.fillMaxWidth().padding(bottom = 4.dp).height(97.dp), shape = RoundedCornerShape(8.dp), base = Color(0x800B0B0F), look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(start = 8.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(144.dp, 81.dp).clip(RoundedCornerShape(6.dp)).background(Cinema.parse(colour))) {
                Picture(picture, Modifier.fillMaxSize())
                if (ep.pct > 0) Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(5.dp).background(Color(0x8C000000))) {
                    Box(Modifier.fillMaxWidth((ep.pct / 100.0).coerceIn(0.0, 1.0).toFloat()).fillMaxHeight().background(Cinema.Coral))
                }
            }
            T(ep.num.toString(), Pc.Num, Modifier.width(56.dp), color = look.sub(Cinema.Dim), maxLines = 1, align = androidx.compose.ui.text.style.TextAlign.Center)
            T(ep.title, Pc.Row, Modifier.weight(1f), color = look.text(), maxLines = 1)
            T(ep.state, Pc.Side, Modifier.padding(start = 16.dp), color = look.sub(), maxLines = 1)
        }
    }
}
