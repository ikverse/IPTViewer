// Movies, Series and My list in the wide layout, as the PC has them: the heading with its
// count ("Movies  32 of 32"), the filter tabs and, while one is open, its values; then the
// poster grid, tiles of at least 190 filling the width.
package app.iptviewer.wide

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.TileMenu
import app.iptviewer.core.FacetValue
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.Tile
import app.iptviewer.screens.returnFocus
import app.iptviewer.state.FilterRowState
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.T
import app.iptviewer.ui.components.Edge
import app.iptviewer.ui.components.edgeBar
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalStage

private fun LazyGridScope.full(key: String, content: @Composable () -> Unit) {
    item(key = key, span = { GridItemSpan(maxLineSpan) }) { content() }
}

/** The grid itself: [head] across the top, then the tiles. */
@Composable
private fun PcGrid(state: LazyGridState, head: @Composable () -> Unit, empty: String?, tiles: List<Tile>, app: AppState) {
    val m = LocalStage.current.margin
    LazyVerticalGrid(
        columns = GridCells.Adaptive(190.dp),
        state = state,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = m.dp, end = m.dp, top = 108.dp, bottom = 40.dp),
        horizontalArrangement = Arrangement.spacedBy(24.dp),
        verticalArrangement = Arrangement.spacedBy(28.dp),
    ) {
        full("head") { head() }
        if (empty != null) full("empty") { PcEmpty(empty, Modifier.padding(top = 0.dp)) }
        items(tiles, key = { it.id }) { t -> PcGridTile(app, t) }
    }
}

@Composable
private fun PcGridTile(app: AppState, t: Tile) {
    androidx.compose.foundation.layout.BoxWithConstraints {
        PcPosterTile(
            t, app.picture(t.id, t.poster), maxWidth,
            onClick = { app.open(t) },
            onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
            onHeart = { app.heart(t.id, t.listed) },
            modifier = Modifier.returnFocus(app, t.id),
        )
    }
}

@Composable
fun WideLibrary(app: AppState, title: String, fs: FilterRowState, filters: List<FilterInfo>, values: List<FacetValue>, total: Int, all: Int, tiles: List<Tile>, grid: LazyGridState) {
    PcGrid(grid, head = {
        Column(Modifier.fillMaxWidth().padding(bottom = 0.dp)) {
            PcHeading(title, if (total >= 0) "$total of ${if (all >= 0) all else total}" else "")
            PcFilters(fs, filters, values)
        }
    }, empty = if (total == 0) "Nothing matches these filters." else null, tiles = tiles, app = app)
}

@Composable
fun WideMyList(app: AppState, tiles: List<Tile>?, grid: LazyGridState) {
    val n = tiles?.size ?: 0
    PcGrid(grid, head = {
        PcHeading("My list", if (tiles == null) "" else if (n == 1) "1 title" else "$n titles")
    }, empty = if (tiles != null && tiles.isEmpty()) "Nothing here yet. Press “Add to my list” on any movie or series." else null, tiles = tiles.orEmpty(), app = app)
}

/** The filter tabs (.ftabs) and, while one is open, its values (.fvalues). */
@Composable
fun PcFilters(state: FilterRowState, filters: List<FilterInfo>, values: List<FacetValue>) {
    if (filters.isEmpty()) return
    Row(Modifier.fillMaxWidth().padding(top = 14.dp).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (f in filters) FTab(FilterRowState.label(f), f.value != null, state.open == f.facet, { state.press(f.facet) })
        if (state.chosen.isNotEmpty()) FTab("Clear filters", false, false, { state.clear() })
    }
    val facet = state.open ?: return
    val cur = state.chosen[facet]
    Row(Modifier.fillMaxWidth().padding(top = 14.dp).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FTab("All", cur == null, false, { state.choose(facet, null) })
        for (v in values) FTab(FilterRowState.valueLabel(v.value, v.label), cur == v.value, false, { state.choose(facet, v.value) }, v.count.toString())
    }
}

/** A filter tab (.tab): 60 seen (67 to tap), chosen lighter, open with the coral line under it. */
@Composable
private fun FTab(text: String, chosen: Boolean, open: Boolean, onClick: () -> Unit, count: String = "") {
    Box(Modifier.height(tap()), contentAlignment = Alignment.Center) {
        Pressable(
            onClick = onClick,
            modifier = Modifier.height(60.dp).edgeBar(open, Edge.BOTTOM),
            shape = if (open) RoundedCornerShape(topStart = 8.dp, topEnd = 8.dp) else RoundedCornerShape(8.dp),
            base = if (chosen) Cinema.On else Cinema.Surface,
            look = FocusLook.Fill,
            contentAlignment = Alignment.Center,
        ) { look ->
            Row(Modifier.padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                T(text, Pc.Nav, color = look.text(if (chosen || open) Cinema.Text else Cinema.Muted), maxLines = 1)
                if (count.isNotEmpty()) T(count, Pc.Small, Modifier.padding(start = 10.dp), color = look.sub(Cinema.Dim), maxLines = 1)
            }
        }
    }
}
