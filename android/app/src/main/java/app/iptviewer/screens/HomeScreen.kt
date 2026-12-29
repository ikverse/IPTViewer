// Home, as the PC app has it: the banner turning through up to five movies every 8 seconds
// (dots, swipe), then the brain's rows in its order, empty rows left out.
package app.iptviewer.screens

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.ui.components.BannerButton
import app.iptviewer.ui.components.BannerRefocus
import app.iptviewer.ui.components.BannerState
import app.iptviewer.ui.components.BannerTurning
import app.iptviewer.ui.components.bannerButton
import androidx.compose.foundation.pager.PagerState
import app.iptviewer.wide.WideHome
import app.iptviewer.TileMenu
import app.iptviewer.TopActions
import app.iptviewer.core.BannerMovie
import app.iptviewer.core.Home
import app.iptviewer.core.HomeRow
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.components.Cta
import app.iptviewer.ui.components.HRow
import app.iptviewer.ui.components.Logo
import app.iptviewer.ui.components.Picture
import app.iptviewer.ui.components.PosterTile
import app.iptviewer.ui.components.PosterWidth
import app.iptviewer.ui.components.WideTile
import app.iptviewer.ui.components.asTile
import app.iptviewer.ui.focus.keyboardMode
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalWindow
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Calendar

private const val TURN_MS = 8_000L

/** Today, in days since 1970-01-01, local (java.time needs Android 8; the app runs on 7). */
private fun today(): Long = Calendar.getInstance().let {
    Math.floorDiv(it.timeInMillis + it.get(Calendar.ZONE_OFFSET) + it.get(Calendar.DST_OFFSET), 86_400_000L)
}

@Composable
fun HomeScreen(app: AppState) {
    val home by produceState<Home?>(null, app.changes, app.refreshes) {
        value = runCatching { app.brain.home(today()) }.getOrNull()
    }
    val wide = LocalWindow.current.wide
    if (wide) {
        WideHome(app, home)
        return
    }
    val list = rememberLazyListState()
    Box(Modifier.fillMaxSize()) {
        LazyColumn(state = list, modifier = Modifier.fillMaxSize()) {
            val h = home
            if (h != null) {
                item("banner") {
                    if (h.banner.isNotEmpty()) Banner(app, h.banner, if (wide) 460.dp else 400.dp) else Spacer(Modifier.height(56.dp))
                }
                item("update") { UpdateNotice(app, 16.dp) }
                for (row in h.rows) {
                    when (row) {
                        is HomeRow.Continue -> if (row.tiles.isNotEmpty()) item("c:" + row.title) {
                            HRow(row.title, row.title) {
                                items(row.tiles, key = { it.key }) { t ->
                                    WideTile(
                                        t, app.services.leftOff(t.key) ?: app.picture(t.id, t.poster),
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
                            HRow(row.title, row.title) {
                                items(row.tiles, key = { it.id }) { c ->
                                    WideTile(
                                        c.asTile(), "", live = true,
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
                            HRow(row.title, row.title) {
                                items(row.tiles, key = { it.id }) { t ->
                                    PosterTile(
                                        t, app.picture(t.id, t.poster),
                                        onClick = { app.open(t) },
                                        onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
                                        modifier = Modifier.keepFocus(app, row.title, t.id).width(PosterWidth),
                                        onHeart = { app.heart(t.id, t.listed) },
                                    )
                                }
                            }
                        }
                    }
                }
                item("end") { Spacer(Modifier.height(24.dp)) }
            }
        }
        // the header over the banner (header.bar.over)
        Row(
            Modifier.fillMaxWidth().height(56.dp)
                .background(Brush.verticalGradient(listOf(Color(0xE60B0B0F), Color(0x000B0B0F))))
                .padding(start = 16.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // a wide window has the side bar's mark already: one logo on screen
            if (!wide) Logo()
            Spacer(Modifier.weight(1f))
            TopActions(app)
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Banner(app: AppState, movies: List<BannerMovie>, height: Dp) {
    val shown = movies.take(5)
    val pager = rememberPagerState(initialPage = app.bannerPage.coerceIn(0, shown.size - 1)) { shown.size }
    val dragged by pager.interactionSource.collectIsDraggedAsState()
    val scope = rememberCoroutineScope()
    // turns every 8 s; waits while a finger holds it, a button is highlighted or a menu is open
    val turning = remember { BannerState() }
    BannerTurning(app, pager, turning, shown.size, dragged)
    LaunchedEffect(pager) { snapshotFlow { pager.currentPage }.collect { app.bannerPage = it } }
    val wide = LocalWindow.current.wide
    // the focus goes to the first banner's Play once, not again each time the banner turns
    val kb = keyboardMode()
    val firstPage = remember { pager.currentPage }
    var focused by rememberSaveable { mutableStateOf(false) }
    Box(Modifier.fillMaxWidth().height(height + 28.dp)) {
        HorizontalPager(pager, Modifier.fillMaxWidth().height(height), key = { shown[it].id }) { i ->
            BannerPage(app, shown[i], wide, start = kb && !focused && i == firstPage, onStarted = { focused = true }, turning, pager, i, shown.size)
        }
        // dots: which movie is on; a tap turns to it
        Row(Modifier.align(Alignment.BottomStart).padding(start = 12.dp).height(28.dp), verticalAlignment = Alignment.CenterVertically) {
            shown.forEachIndexed { i, _ ->
                val on = i == pager.currentPage
                Pressable(
                    onClick = { scope.launch { pager.animateScrollToPage(i) } },
                    modifier = Modifier.height(24.dp).width(if (on) 36.dp else 20.dp),
                    shape = RoundedCornerShape(12.dp),
                    look = FocusLook.Ring,
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.clip(if (on) RoundedCornerShape(4.dp) else CircleShape).background(if (on) Cinema.Coral else Color(0x99F4F2EE)).size(width = if (on) 28.dp else 8.dp, height = 8.dp))
                }
            }
        }
    }
}

@Composable
private fun BannerPage(app: AppState, m: BannerMovie, wide: Boolean, start: Boolean, onStarted: () -> Unit, turning: BannerState, pager: PagerState, page: Int, count: Int) {
    // a remote or keyboard starts on the banner's Play, as on the PC
    val play = remember { FocusRequester() }
    val info = remember { FocusRequester() }
    val list = remember { FocusRequester() }
    BannerRefocus(turning, pager, page, mapOf(BannerButton.PLAY to play, BannerButton.INFO to info, BannerButton.LIST to list))
    if (start) {
        LaunchedEffect(Unit) {
            // the pager attaches its pages a frame after they are composed
            withFrameNanos { }
            if (runCatching { play.requestFocus() }.isSuccess) onStarted()
        }
    }
    Box(Modifier.fillMaxSize()) {
        // .heroart: the colour, the poster, the fade to the ground
        Box(Modifier.fillMaxSize().background(Cinema.parse(m.colour))) {
            Picture(app.picture(m.id, m.poster), Modifier.fillMaxSize())
            Box(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(300.dp).background(
                    Brush.verticalGradient(0f to Color(0x000B0B0F), 0.45f to Color(0xD90B0B0F), 0.9f to Cinema.Ground),
                ),
            )
        }
        Column(Modifier.align(Alignment.BottomStart).padding(horizontal = 16.dp).fillMaxWidth(if (wide) 0.6f else 1f)) {
            T(m.kicker, Type.Kicker, maxLines = 1)
            T(m.title, Type.Hero.copy(fontSize = if (wide) 44.sp else 36.sp, lineHeight = if (wide) 50.sp else 42.sp), Modifier.padding(top = 2.dp, bottom = 6.dp), maxLines = 2)
            T(m.meta, Type.Meta, maxLines = 2)
            Row(Modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Cta("Play", { app.playMovie(m.id) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.PLAY), primary = true, ic = Ic.Play, padding = 14.dp, focusRequester = play)
                Cta("More info", { app.openId(m.id) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.INFO), padding = 14.dp, focusRequester = info)
                Cta(m.listLabel, { app.toggleList(m.id, !m.listed) }, Modifier.bannerButton(turning, pager, page, count, BannerButton.LIST), padding = 14.dp, focusRequester = list)
            }
        }
    }
}
