// Search: the field in the header; with nothing typed, recent searches and "Try a search";
// then the results grouped Channels / Movies / Series with logos and posters, and the words the
// brain read as filters ("Filters understood: Arabic · Comedy"). A wide window has the PC's
// layout (wide/WideSearch.kt).
package app.iptviewer.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.state.Qualities
import app.iptviewer.wide.WideSearch
import app.iptviewer.TileMenu
import app.iptviewer.core.SearchResults
import app.iptviewer.core.Tile
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.components.Empty
import app.iptviewer.ui.components.H2
import app.iptviewer.ui.components.IconButton
import app.iptviewer.ui.components.LineItem
import app.iptviewer.ui.components.ResultItem
import app.iptviewer.ui.components.SearchBox
import app.iptviewer.ui.layout.LocalWindow
import kotlinx.coroutines.delay
import java.util.Calendar

@Composable
fun SearchScreen(app: AppState) {
    val q = app.searchQuery
    var results by remember { mutableStateOf<SearchResults?>(null) }
    LaunchedEffect(q, app.lists) {
        if (q.isBlank()) {
            results = null
            return@LaunchedEffect
        }
        delay(120)
        // a newer search makes this one answer null: keep what is shown
        runCatching { app.brain.search(q) }.getOrNull()?.let { results = it }
    }
    val suggestions by produceState(emptyList<String>()) {
        value = runCatching { app.brain.suggestions(Calendar.getInstance().get(Calendar.YEAR)) }.getOrDefault(emptyList())
    }
    val recent by app.services.recentSearches.collectAsState()
    // each title's qualities, for the right end of its result (read once per catalogue)
    val quals by produceState(emptyMap<String, String>(), app.changes, app.lists) {
        value = runCatching { Qualities.index(app.brain) }.getOrDefault(emptyMap())
    }
    val field = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { field.requestFocus() } }
    val wide = LocalWindow.current.wide

    val header: @Composable () -> Unit = {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(start = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(Ic.Back, "Back", { app.back() })
            SearchBox(q, { app.searchQuery = it }, { app.services.rememberSearch(q) }, Modifier.weight(1f).padding(start = 4.dp), field)
        }
    }
    val pick: (String) -> Unit = { app.searchQuery = it; app.services.rememberSearch(it) }

    if (wide) {
        WideSearch(app, results, recent, suggestions, field, pick, quals)
    } else {
        Column(Modifier.fillMaxSize()) {
            header()
            LazyColumn(Modifier.fillMaxSize(), state = rememberLazyListState(), contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 24.dp)) {
                if (q.isBlank()) startLists(recent, suggestions, pick) { app.services.forgetSearches() }
                else resultsOf(app, q, results, quals)
            }
        }
    }
}

private fun LazyListScope.startLists(recent: List<String>, suggestions: List<String>, pick: (String) -> Unit, forget: () -> Unit) {
    if (recent.isNotEmpty()) {
        item("rh") { Group("Recent searches") }
        items(recent, key = { "r:$it" }) { LineItem(it, { pick(it) }, ic = Ic.Rewind) }
        item("rc") { LineItem("Clear recent searches", forget, ic = Ic.Cross) }
    }
    if (suggestions.isNotEmpty()) {
        item("th") { Group("Try a search") }
        items(suggestions, key = { "s:$it" }) { LineItem(it, { pick(it) }, ic = Ic.Search) }
    }
}

@Composable
private fun Group(title: String) {
    H2(title, Modifier.padding(start = 0.dp))
}

private fun LazyListScope.resultsOf(app: AppState, q: String, r: SearchResults?, quals: Map<String, String>) {
    if (r == null) return
    if (r.tags.isNotEmpty()) item("tags") {
        T("Filters understood: ${r.tags.joinToString(" · ")}", Type.Kicker, Modifier.padding(start = 8.dp, end = 8.dp, top = 14.dp))
    }
    val none = r.channels.isEmpty() && r.movies.isEmpty() && r.series.isEmpty()
    if (none) {
        item("none") {
            Column {
                H2("No results for “$q”")
                Empty("Check the spelling, or try a channel name or number.", Modifier.padding(top = 0.dp))
            }
        }
        return
    }
    if (r.channels.isNotEmpty()) {
        item("ch") { Group("Channels") }
        items(r.channels, key = { "c:" + it.id }) { c ->
            ResultItem(c.name, "", c.versionsLine, c.colour, c.logo, poster = false, modifier = Modifier.keepFocus(app, "search", c.id), onClick = {
                app.services.rememberSearch(q)
                app.playChannel(c.id, 0, null)
            })
        }
    }
    fun titles(head: String, label: String, list: List<Tile>) {
        if (list.isEmpty()) return
        item("h:$head") { Group(head) }
        items(list, key = { "t:" + it.id }) { t ->
            ResultItem(
                t.title, listOf(label, t.caption).filter { it.isNotEmpty() }.joinToString(" · "), quals[t.id] ?: "", t.colour, app.picture(t.id, t.poster), poster = true,
                onClick = { app.services.rememberSearch(q); app.open(t) },
                modifier = Modifier.keepFocus(app, "search", t.id),
                onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
            )
        }
    }
    titles("Movies", "Movie", r.movies)
    titles("Series", "Series", r.series)
}
