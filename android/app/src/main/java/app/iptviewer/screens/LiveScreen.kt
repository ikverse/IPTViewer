// Live TV: the categories ("Favourites" and "All" first), the filters, and the channels with
// their numbers in a fixed column, the versions they come in and the favourite star. A tap plays
// the best version; a long press opens the version picker. No guide: the provider sends none.
// On a wide window the categories and the channels stand side by side.
package app.iptviewer.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.wide.WideLive
import app.iptviewer.ChannelMenu
import app.iptviewer.TopActions
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.FacetValue
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.LiveCategory
import app.iptviewer.core.Lists
import app.iptviewer.core.SettingKeys
import app.iptviewer.state.Paged
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.components.ChannelItem
import app.iptviewer.ui.components.Empty
import app.iptviewer.ui.components.FilterRow
import app.iptviewer.ui.components.Header
import app.iptviewer.ui.components.OptionItem
import app.iptviewer.ui.components.TabsRow
import app.iptviewer.ui.layout.LocalWindow

@Composable
fun LiveScreen(app: AppState) {
    val fs = app.filters.getValue(Lists.LIVE)
    val chosen = fs.chosen
    val cats by produceState(emptyList<LiveCategory>(), chosen, app.changes, app.lists) {
        value = runCatching { app.brain.liveCategories(chosen) }.getOrDefault(emptyList())
    }
    val filters by produceState(emptyList<FilterInfo>(), chosen, app.lists) {
        value = runCatching { app.brain.filters(Lists.LIVE, chosen) }.getOrDefault(emptyList())
        fs.keepOnly(value.map { it.facet })
    }
    val values by produceState(emptyList<FacetValue>(), fs.open, chosen, app.lists) {
        val f = fs.open
        value = if (f == null) emptyList() else runCatching { app.brain.filterValues(Lists.LIVE, f, chosen) }.getOrDefault(emptyList())
    }
    // Live TV › Matches heads the categories while Settings › Matches is on
    val matchesOn by produceState(false, app.changes) {
        value = runCatching { app.brain.settings().firstOrNull { it.key == SettingKeys.MATCHES }?.value != "Off" }.getOrDefault(false)
    }
    if (!matchesOn && app.liveCategory == "Matches") LaunchedEffect(Unit) { app.liveCategory = "Favourites" }
    val cat = app.liveCategory
    val matches = if (matchesOn) rememberMatches(app, if (cat == "Matches") app.matchesFilter else "All") else null
    val paged = remember(cat, chosen) { Paged(200) { from, count -> app.brain.channels(cat, chosen, from, count) } }
    val list = rememberLazyListState()
    val seen = remember { intArrayOf(app.lists) }
    LaunchedEffect(paged, app.changes, app.lists) {
        val at = list.firstVisibleItemIndex
        val top = if (seen[0] != app.lists && at > 0) paged.items.getOrNull(at)?.let { app.nowAt(it.id) } else null
        if (seen[0] != app.lists) {
            // a category the new lists do not have: the first one there is
            val names = runCatching { app.brain.liveCategories(chosen) }.getOrDefault(emptyList()).map { it.name }
            if (names.isNotEmpty() && cat != "Matches" && cat !in names) app.liveCategory = names.first()
        }
        seen[0] = app.lists
        paged.refresh()
        // the channel at the top of the view stays there
        val now = if (top == null) -1 else paged.items.indexOfFirst { it.id == top }
        if (now >= 0 && now != at) list.scrollToItem(now, list.firstVisibleItemScrollOffset)
    }
    LaunchedEffect(paged, list) {
        snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }.collect { paged.near(it) }
    }
    // Back closes an open values row first
    BackHandler(enabled = fs.open != null) { fs.close() }

    val wide = LocalWindow.current.wide
    if (wide) {
        WideLive(app, fs, cats, filters, values, paged, list, cat, matches)
        return
    }
    Column(Modifier.fillMaxSize()) {
        Header("Live TV") { TopActions(app) }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                // categories down the start side
                LazyColumn(Modifier.width(300.dp).fillMaxHeight(), contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 24.dp)) {
                    itemsIndexed(cats, key = { _, c -> c.name }) { _, c ->
                        OptionItem(c.name, { app.liveCategory = c.name }, on = c.name == cat, side = c.count.toString())
                    }
                }
                Box(Modifier.width(1.dp).fillMaxHeight().background(Cinema.Line))
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    FilterRow(fs, filters, values, onChanged = {})
                    Channels(app, paged, list, cat, chosen.isNotEmpty())
                }
            }
        } else {
            val names = (if (matches != null) listOf("Matches") else emptyList()) + cats.map { it.name }
            val sides = (if (matches != null) listOf(liveLabel(matches)) else emptyList()) + cats.map { it.count.toString() }
            TabsRow(names, cat, { app.liveCategory = it }, sides = sides)
            if (matches != null && cat == "Matches") {
                PhoneMatches(app, matches)
            } else {
                FilterRow(fs, filters, values, onChanged = {})
                Channels(app, paged, list, cat, chosen.isNotEmpty())
            }
        }
    }
}

@Composable
private fun Channels(app: AppState, paged: Paged<ChannelRow>, list: LazyListState, cat: String, filtered: Boolean) {
    if (paged.total == 0) {
        Empty(
            if (cat == "Favourites" && !filtered) "No favourite channels yet. Open All and press the star beside a channel."
            else "No channels match these filters.",
        )
        return
    }
    LazyColumn(state = list, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 8.dp, end = 8.dp, top = 4.dp, bottom = 24.dp)) {
        itemsIndexed(paged.items, key = { _, c -> c.id }) { _, c ->
            ChannelItem(
                c,
                onClick = { app.playChannel(c.id, 0, cat) },
                onStar = { app.toggleFavourite(c.id, !c.fav) },
                onLongClick = { app.channelMenu = ChannelMenu(c.id, c.name, c.versions.map { it.label }, c.fav, cat) },
                modifier = Modifier.keepFocus(app, "live", c.id).fillMaxWidth().padding(vertical = 0.dp),
            )
        }
    }
}
