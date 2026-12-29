// Home in the wide layout, as the PC has it: the banner 560 high with its picture behind the
// top bar, the words on the left and the poster on the right, turning every 8 seconds (swipe
// too), the dots under the buttons; then the rows, their tiles filling the row's width.
package app.iptviewer.wide

import app.iptviewer.screens.keepFocus
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.ui.components.BannerButton
import app.iptviewer.ui.components.BannerRefocus
import app.iptviewer.ui.components.BannerState
import app.iptviewer.ui.components.BannerTurning
import app.iptviewer.ui.components.bannerButton
import androidx.compose.foundation.pager.PagerState
import app.iptviewer.TileMenu
import app.iptviewer.core.BannerMovie
import app.iptviewer.core.Home
import app.iptviewer.core.HomeRow
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.T
import app.iptviewer.ui.components.Art
import app.iptviewer.ui.components.asTile
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.focus.keyboardMode
import app.iptviewer.ui.layout.LocalStage
import app.iptviewer.screens.UpdateNotice
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val TURN_MS = 8_000L

@Composable
fun WideHome(app: AppState, home: Home?) {
    val list = rememberLazyListState()
    // the top bar turns solid once Home moves from its top, as on the PC; clear again on leaving
    LaunchedEffect(list) {
        snapshotFlow { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 }.collect { app.homeScrolled = it }
    }
    DisposableEffect(Unit) { onDispose { app.homeScrolled = false } }
    LazyColumn(state = list, modifier = Modifier.fillMaxSize()) {
        val h = home ?: return@LazyColumn
        item("banner") { if (h.banner.isNotEmpty()) Hero(app, h.banner) else Spacer(Modifier.height(120.dp)) }
        item("update") { UpdateNotice(app, LocalStage.current.margin.dp) }
        for (row in h.rows) {
            when (row) {
                is HomeRow.Continue -> if (row.tiles.isNotEmpty()) item("c:" + row.title) {
                    PcTileRow(row.title, 320f) { w ->
                        items(row.tiles, key = { it.key }) { t ->
                            PcWideTile(
                                t, app.services.leftOff(t.key) ?: app.picture(t.id, t.poster), w,
                                onClick = { app.playKey(t.key) },
                                onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed, t.key) },
                                onHeart = { app.heart(t.id, t.listed) },
                                onRemove = { app.askRemoveContinue(t.key, t.title) },
                                modifier = Modifier.keepFocus(app, row.title, t.key),
                            )
                        }
                    }
                }
                is HomeRow.Live -> if (row.tiles.isNotEmpty()) item("l:" + row.title) {
                    PcTileRow(row.title, 320f) { w ->
                        items(row.tiles, key = { it.id }) { c ->
                            PcWideTile(
                                c.asTile(), "", w, live = true,
                                onClick = { app.playChannel(c.id, c.version) },
                                onLongClick = { app.tileMenu = TileMenu(c.id, c.name, c.fav, recentChannel = true) },
                                onHeart = { app.toggleFavourite(c.id, !c.fav) },
                                onRemove = { app.askRemoveRecentChannel(c.id, c.name) },
                                modifier = Modifier.keepFocus(app, row.title, c.id),
                            )
                        }
                    }
                }
                is HomeRow.Posters -> if (row.tiles.isNotEmpty()) item("p:" + row.title) {
                    PcTileRow(row.title, 190f) { w ->
                        items(row.tiles, key = { it.id }) { t ->
                            PcPosterTile(
                                t, app.picture(t.id, t.poster), w,
                                onClick = { app.open(t) },
                                onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
                                onHeart = { app.heart(t.id, t.listed) },
                                modifier = Modifier.keepFocus(app, row.title, t.id),
                            )
                        }
                    }
                }
            }
        }
        item("end") { Spacer(Modifier.height(24.dp)) }
    }
}

/** Takes [h] of room in its list but draws [full] high (the banner's picture runs under the first row's heading). */
private fun Modifier.overhang(full: Int): Modifier = layout { m, c ->
    val p = m.measure(c.copy(minHeight = full.dp.roundToPx(), maxHeight = full.dp.roundToPx()))
    layout(p.width, c.maxHeight) { p.place(0, 0) }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Hero(app: AppState, movies: List<BannerMovie>) {
    val st = LocalStage.current
    val m = st.margin
    val shown = movies.take(5)
    val pager = rememberPagerState(initialPage = app.bannerPage.coerceIn(0, shown.size - 1)) { shown.size }
    val dragged by pager.interactionSource.collectIsDraggedAsState()
    val scope = rememberCoroutineScope()
    val turning = remember { BannerState() }
    BannerTurning(app, pager, turning, shown.size, dragged)
    LaunchedEffect(pager) { snapshotFlow { pager.currentPage }.collect { app.bannerPage = it } }
    val kb = keyboardMode()
    val firstPage = remember { pager.currentPage }
    var focused by rememberSaveable { mutableStateOf(false) }
    Box(Modifier.fillMaxWidth().height(560.dp)) {
        HorizontalPager(pager, Modifier.fillMaxWidth().overhang(660), key = { shown[it].id }) { i ->
            HeroPage(app, shown[i], start = kb && !focused && i == firstPage, onStarted = { focused = true }, turning, pager, i, shown.size)
        }
        // .dots, under the buttons: which movie is on; a tap turns to it
        Row(Modifier.offset(x = m.dp, y = (437f - st.tap / 2f).dp).height(tap()), verticalAlignment = Alignment.CenterVertically) {
            shown.forEachIndexed { i, _ ->
                val on = i == pager.currentPage
                Pressable(
                    onClick = { scope.launch { pager.animateScrollToPage(i) } },
                    modifier = Modifier.height(tap()).width(if (on) 44.dp else 26.dp),
                    shape = RoundedCornerShape(12.dp),
                    look = FocusLook.Ring,
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Box(Modifier.size(width = if (on) 28.dp else 10.dp, height = 10.dp).clip(RoundedCornerShape(5.dp)).background(if (on) Cinema.Coral else Color(0x80F4F2EE)))
                }
            }
        }
    }
}

@Composable
private fun HeroPage(app: AppState, b: BannerMovie, start: Boolean, onStarted: () -> Unit, turning: BannerState, pager: PagerState, page: Int, count: Int) {
    val st = LocalStage.current
    val m = st.margin
    val play = remember { FocusRequester() }
    val info = remember { FocusRequester() }
    val list = remember { FocusRequester() }
    BannerRefocus(turning, pager, page, mapOf(BannerButton.PLAY to play, BannerButton.INFO to info, BannerButton.LIST to list))
    if (start) LaunchedEffect(Unit) {
        withFrameNanos { }
        if (runCatching { play.requestFocus() }.isSuccess) onStarted()
    }
    val colour = Cinema.parse(b.colour)
    Box(Modifier.fillMaxSize()) {
        // .heroart: the title's colour, darker to the left and fading into the ground at the bottom
        Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(colour.copy(alpha = 0.85f), colour, colour.copy(alpha = 0.7f)))))
        Box(Modifier.fillMaxHeight().fillMaxWidth(0.7f).background(Brush.horizontalGradient(listOf(Color(0xE00B0B0F), Color(0x000B0B0F)))))
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(300.dp).background(Brush.verticalGradient(listOf(Color(0x000B0B0F), Cinema.Ground))))
        // .heropic: the poster on the right
        val right = if (st.narrow) m else m + 120f
        Art(
            b.colour, b.title, app.picture(b.id, b.poster),
            Modifier.align(Alignment.TopEnd).padding(top = 120.dp, end = right.dp).size(273.dp, 405.dp),
            shape = RoundedCornerShape(10.dp), titleStyle = Pc.H2, pad = 18.dp,
        )
        // .herotext
        Column(Modifier.padding(start = m.dp, top = 132.dp, end = (right + 273f + 40f).dp)) {
            T(b.kicker, Pc.Kicker, Modifier.padding(bottom = 10.dp), maxLines = 1)
            T(b.title, Pc.Hero, maxLines = 1)
            T(b.meta, Pc.Meta, Modifier.padding(top = 12.dp), maxLines = 1)
            Row(Modifier.padding(top = 30.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                PcCta("Play", { app.playMovie(b.id) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.PLAY), primary = true, ic = Ic.Play, focusRequester = play)
                PcCta("More info", { app.openId(b.id) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.INFO), focusRequester = info)
                PcCta(b.listLabel, { app.toggleList(b.id, !b.listed) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.LIST), focusRequester = list)
            }
        }
    }
}
