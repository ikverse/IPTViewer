// Movies and Series: the filter row, the count, and the whole list as a poster grid (paged
// from the brain, no cap). Tiles keep their size; a wider window gets more columns. My list
// is the same grid without filters.
package app.iptviewer.screens

import androidx.compose.ui.focus.onFocusChanged
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.focus.focusRequester
import app.iptviewer.ui.focus.keyboardMode
import app.iptviewer.core.Id
import androidx.compose.foundation.layout.Column
import app.iptviewer.AppState
import app.iptviewer.ui.layout.LocalWindow
import app.iptviewer.wide.WideLibrary
import app.iptviewer.wide.WideMyList
import app.iptviewer.TileMenu
import app.iptviewer.TopActions
import app.iptviewer.core.FacetValue
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.Lists
import app.iptviewer.core.Tile
import app.iptviewer.state.Paged
import app.iptviewer.ui.components.CountLine
import app.iptviewer.ui.components.Empty
import app.iptviewer.ui.components.FilterRow
import app.iptviewer.ui.components.Header
import app.iptviewer.ui.components.PosterTile

/** Poster columns: at least 104 dp each, so a phone gets three and wider windows more. */
val GridColumns = GridCells.Adaptive(104.dp)

private fun LazyGridScope.full(key: String, content: @Composable () -> Unit) {
    item(key = key, span = { GridItemSpan(maxLineSpan) }) { content() }
}

@Composable
fun LibraryScreen(app: AppState, listName: String) {
    val fs = app.filters.getValue(listName)
    val chosen = fs.chosen
    val filters by produceState(emptyList<FilterInfo>(), listName, chosen, app.detailsIn, app.lists) {
        value = runCatching { app.brain.filters(listName, chosen) }.getOrDefault(emptyList())
        fs.keepOnly(value.map { it.facet })
    }
    val values by produceState(emptyList<FacetValue>(), listName, fs.open, chosen, app.lists) {
        val f = fs.open
        // without a filter the list stays the same, so it is not loaded again
        if (f != null) app.takeDetails(again = chosen.isNotEmpty())
        value = if (f == null) emptyList() else runCatching { app.brain.filterValues(listName, f, chosen) }.getOrDefault(emptyList())
    }
    val all by produceState(-1, listName, app.changes, app.lists) {
        val s = runCatching { app.brain.summary() }.getOrNull()
        value = if (listName == Lists.MOVIES) s?.movies ?: -1 else s?.series ?: -1
    }
    val paged = remember(listName, chosen) { Paged(120) { from, count -> app.brain.titles(listName, chosen, from, count) } }
    val grid = rememberLazyGridState()
    val seen = remember { intArrayOf(app.lists) }
    LaunchedEffect(paged, app.changes, app.lists) {
        // after a refresh the title at the top of the view stays there (the head is item 0)
        val at = grid.firstVisibleItemIndex - 1
        val top = if (seen[0] != app.lists) paged.items.getOrNull(at)?.let { app.nowAt(it.id) } else null
        seen[0] = app.lists
        paged.refresh()
        val now = if (top == null) -1 else paged.items.indexOfFirst { it.id == top }
        if (now >= 0 && now != at) grid.scrollToItem(now + 1, grid.firstVisibleItemScrollOffset)
    }
    LaunchedEffect(paged, grid) {
        snapshotFlow { grid.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }.collect { paged.near(it) }
    }
    BackHandler(enabled = fs.open != null) { fs.close() }
    if (LocalWindow.current.wide) {
        WideLibrary(app, if (listName == Lists.MOVIES) "Movies" else "Series", fs, filters, values, paged.total, all, paged.items, grid)
        return
    }

    LazyVerticalGrid(
        columns = GridColumns,
        state = grid,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        full("head") {
            Column {
                Header(if (listName == Lists.MOVIES) "Movies" else "Series", modifier = Modifier.negative16()) { TopActions(app) }
                FilterRow(fs, filters, values, onChanged = {}, modifier = Modifier.negative16())
                val total = paged.total
                if (total >= 0) CountLine("$total of ${if (all >= 0) all else total}", Modifier.negative16())
            }
        }
        if (paged.total == 0) full("empty") { Empty("Nothing matches these filters.", Modifier.negative16()) }
        items(paged.items, key = { it.id }) { t -> GridTile(app, t) }
    }
}

@Composable
fun GridTile(app: AppState, t: Tile) {
    PosterTile(
        t, app.picture(t.id, t.poster),
        onClick = { app.open(t) },
        onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
        modifier = Modifier.returnFocus(app, t.id),
        onHeart = { app.heart(t.id, t.listed) },
    )
}

@Composable
fun MyListScreen(app: AppState) {
    val tiles by produceState<List<Tile>?>(null, app.changes, app.lists) { value = runCatching { app.brain.myList() }.getOrDefault(emptyList()) }
    if (LocalWindow.current.wide) {
        WideMyList(app, tiles, rememberLazyGridState())
        return
    }
    LazyVerticalGrid(
        columns = GridColumns,
        state = rememberLazyGridState(),
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        full("head") { Header("My list", onBack = { app.back() }, modifier = Modifier.negative16()) }
        val t = tiles
        if (t != null && t.isEmpty()) full("empty") { Empty("Nothing here yet. Press “Add to my list” on any movie or series.", Modifier.negative16()) }
        if (t != null) items(t, key = { it.id }) { GridTile(app, it) }
    }
}

/** The grid has 16 dp at its sides; its full-width rows (header, filters) reach the edges as on the other screens. */
private fun Modifier.negative16(): Modifier = layoutWide(16.dp)

/** Widens a child by [by] on each side (to undo a list's side padding). */
fun Modifier.layoutWide(by: Dp): Modifier = this.layout { measurable, constraints ->
    val extra = by.roundToPx() * 2
    val p = measurable.measure(constraints.copy(minWidth = constraints.minWidth + extra, maxWidth = constraints.maxWidth + extra))
    layout(constraints.maxWidth, p.height) { p.place(-by.roundToPx(), 0) }
}

/**
 * Back from a title's page lands on the poster it was opened from: with a keyboard or remote
 * the focus goes back to it (the grid's scroll place and the filters are kept anyway).
 */
@Composable
fun Modifier.returnFocus(app: AppState, id: Id): Modifier {
    val kept = this.keepFocus(app, "grid", id)
    if (app.returnTo != id) return kept
    val fr = remember { androidx.compose.ui.focus.FocusRequester() }
    val kb = keyboardMode()
    LaunchedEffect(Unit) {
        androidx.compose.runtime.withFrameNanos { }
        if (kb) runCatching { fr.requestFocus() }
        app.returnTo = null
    }
    return kept.then(Modifier.focusRequester(fr))
}

/**
 * The keys' focus follows its title or channel through a refresh that moved it: [place] tells
 * two tiles of one title apart (Home's rows).
 */
@Composable
fun Modifier.keepFocus(app: AppState, place: String, id: Id): Modifier {
    val spot = "$place|$id"
    val fr = remember { androidx.compose.ui.focus.FocusRequester() }
    if (app.refocus == spot) LaunchedEffect(spot) {
        androidx.compose.runtime.withFrameNanos { }
        runCatching { fr.requestFocus() }
        app.refocus = null
    }
    return this.then(
        Modifier.focusRequester(fr).onFocusChanged {
            if (it.hasFocus) app.focused = spot else if (app.focused == spot) app.focused = null
        },
    )
}
