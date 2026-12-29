// A movie's or series' page: the poster on top, what the provider's text says, the Play or
// Resume button with the brain's words, Add to my list, then the seasons and episodes (with
// the left-off picture and progress) or "More …" titles. On a wide window the poster stands
// beside the episodes.
package app.iptviewer.screens

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.wide.WideDetail
import app.iptviewer.TileMenu
import app.iptviewer.core.Detail
import app.iptviewer.core.Id
import app.iptviewer.core.TitleKind
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.components.Art
import app.iptviewer.ui.components.Cta
import app.iptviewer.ui.components.EpisodeItem
import app.iptviewer.ui.components.H2
import app.iptviewer.ui.components.HRow
import app.iptviewer.ui.components.Header
import app.iptviewer.ui.components.IconButton
import app.iptviewer.ui.components.PosterTile
import app.iptviewer.ui.components.PosterWidth
import app.iptviewer.ui.components.Spinner
import app.iptviewer.ui.components.TabsRow
import app.iptviewer.ui.focus.FocusFirst
import app.iptviewer.ui.layout.LocalWindow

@Composable
fun DetailScreen(app: AppState, id: Id) {
    // (kept when a refresh gives the title a new id)
    var season by rememberSaveable { mutableStateOf<Int?>(null) }
    val detail by produceState<Detail?>(null, id, season, app.changes, app.refreshes) {
        if (app.kindOf(id) == TitleKind.SERIES) runCatching { app.services.loadEpisodes(id) }
        value = runCatching { app.brain.detail(id, season) }.getOrNull()
    }
    val d = detail
    val wide = LocalWindow.current.wide
    if (d == null) {
        Column(Modifier.fillMaxSize()) {
            if (!wide) Header("", onBack = { app.back() })
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Spinner() }
        }
        return
    }
    val list = rememberLazyListState()
    val playFocus = remember { FocusRequester() }
    if (wide) {
        WideDetail(app, d, playFocus) { season = it }
    } else {
        LazyColumn(state = list, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            item("head") {
                // .dhead: the poster across the top, Back over it
                Box(Modifier.fillMaxWidth().height(232.dp)) {
                    Art(d.colour, d.title, app.picture(d.id, d.poster), Modifier.fillMaxSize(), shape = RoundedCornerShape(0.dp), titleStyle = Type.Hero.copy(fontSize = 30.sp, lineHeight = 34.sp), pad = 16.dp)
                    IconButton(Ic.Back, "Back", { app.back() }, Modifier.padding(6.dp), base = Cinema.Ground.copy(alpha = 0.6f))
                }
            }
            item("info") { Info(app, d, playFocus, top = 14.dp) }
            rest(app, d) { season = it }
        }
    }
    FocusFirst(playFocus)
}

@Composable
private fun Info(app: AppState, d: Detail, playFocus: FocusRequester, top: androidx.compose.ui.unit.Dp) {
    Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = top)) {
        T(d.kicker, Type.Kicker, maxLines = 1)
        T(d.title, Type.Title, Modifier.padding(top = 2.dp, bottom = 4.dp), maxLines = 3)
        if (d.meta.isNotEmpty()) T(d.meta, Type.Meta, maxLines = 2)
        if (d.tagline.isNotEmpty()) T(d.tagline, Type.MetaDim, maxLines = 2)
        FlowRow(Modifier.padding(vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Cta(d.play.label, {
                if (d.kind == TitleKind.SERIES) app.playEpisode(d.play.key) else app.playMovie(d.id)
            }, primary = true, ic = Ic.Play, padding = 14.dp, focusRequester = playFocus)
            Cta(d.listLabel, { app.toggleList(d.id, !d.listed) }, padding = 14.dp)
        }
        T(d.fromCategories, Type.From, Modifier.padding(top = 0.dp), maxLines = 1)
        T(d.fromListed, Type.From, Modifier.padding(top = 2.dp), maxLines = 1)
    }
}

private fun LazyListScope.rest(app: AppState, d: Detail, onSeason: (Int) -> Unit) {
    if (d.kind == TitleKind.SERIES) {
        if (d.seasons.isNotEmpty()) {
            item("seasons") {
                Box(Modifier.padding(top = 18.dp)) {
                    TabsRow(d.seasons, d.seasons.getOrElse(d.season - 1) { "" }, { s -> onSeason(d.seasons.indexOf(s) + 1) })
                }
            }
        }
        items(d.episodes, key = { it.key }) { ep ->
            EpisodeItem(ep, d.colour, app.services.leftOff(ep.key) ?: ep.picture, { app.playEpisode(ep.key) }, Modifier.keepFocus(app, "ep", ep.key).padding(horizontal = 8.dp))
        }
        if (d.seasons.isEmpty()) item("wait") { H2("The episode list has not arrived yet.") }
    } else if (d.more.isNotEmpty()) {
        item("more") {
            HRow(d.moreTitle, "more") {
                items(d.more, key = { it.id }) { t ->
                    PosterTile(t, app.picture(t.id, t.poster), { app.open(t) }, { app.tileMenu = TileMenu(t.id, t.title, t.listed) }, Modifier.keepFocus(app, "more", t.id).width(PosterWidth), onHeart = { app.heart(t.id, t.listed) })
                }
            }
        }
    }
}
