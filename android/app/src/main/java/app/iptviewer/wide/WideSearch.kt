// Search in the wide layout: the PC's search box at the top under the top bar (typed on the
// device's own keyboard: there is no on-screen keyboard on Android, by the user's choice of
// 2026-12-18), and the results across the full width under it in the PC's result style.
package app.iptviewer.wide

import app.iptviewer.screens.keepFocus
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.TileMenu
import app.iptviewer.core.SearchResults
import app.iptviewer.core.Tile
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Fonts
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.components.Dot
import app.iptviewer.ui.components.PasteArea
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalStage

@Composable
fun WideSearch(app: AppState, results: SearchResults?, recent: List<String>, suggestions: List<String>, field: FocusRequester, pick: (String) -> Unit, quals: Map<String, String> = emptyMap()) {
    val m = LocalStage.current.margin
    val q = app.searchQuery
    Column(Modifier.fillMaxSize().padding(start = m.dp, end = m.dp, top = 120.dp)) {
        // .qbox
        Row(
            Modifier.fillMaxWidth().height(72.dp).clip(RoundedCornerShape(10.dp)).background(Cinema.Surface).padding(horizontal = 22.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Ic.Search, Cinema.Dim, 26.dp)
            Spacer(Modifier.width(14.dp))
            PasteArea(q, { app.searchQuery = it }, Modifier.weight(1f)) {
            BasicTextField(
                value = q,
                onValueChange = { app.searchQuery = it },
                modifier = Modifier.fillMaxWidth().focusRequester(field),
                singleLine = true,
                textStyle = Pc.Field.copy(color = Cinema.Text, textDirection = TextDirection.Content, fontFamily = Fonts.of(q)),
                cursorBrush = SolidColor(Cinema.Coral),
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { app.services.rememberSearch(q) }),
                decorationBox = { inner ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (q.isEmpty()) T("Channels, movies, series", Pc.Field.copy(color = Cinema.Dim), maxLines = 1)
                        inner()
                    }
                },
            )
            }
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 26.dp, bottom = 40.dp)) {
            if (q.isBlank()) {
                if (recent.isNotEmpty()) {
                    item("rh") { Head("Recent searches") }
                    items(recent, key = { "r:$it" }) { Line(it, Ic.Rewind) { pick(it) } }
                    item("rc") { Line("Clear recent searches", Ic.Cross) { app.services.forgetSearches() } }
                    item("gap") { Spacer(Modifier.height(22.dp)) }
                }
                if (suggestions.isNotEmpty()) {
                    item("th") { Head("Try a search") }
                    items(suggestions, key = { "s:$it" }) { Line(it, Ic.Search) { pick(it) } }
                }
            } else results(app, q, results, quals)
        }
    }
}

@Composable
private fun Head(text: String) = T(text, Pc.Head, Modifier.height(56.dp), maxLines = 1)

/** A suggestion or a recent search: 72 high. */
@Composable
private fun Line(text: String, ic: Ic, onClick: () -> Unit) {
    Pressable(onClick = onClick, modifier = Modifier.fillMaxWidth().height(72.dp).padding(bottom = 4.dp), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(ic, look.sub(Cinema.Dim), 24.dp)
            Spacer(Modifier.width(18.dp))
            T(text, Pc.Row, Modifier.weight(1f), color = look.text(), maxLines = 1)
        }
    }
}

private fun LazyListScope.results(app: AppState, q: String, r: SearchResults?, quals: Map<String, String>) {
    if (r == null) return
    if (r.tags.isNotEmpty()) item("tags") { T("Filters understood: ${r.tags.joinToString(" · ")}", Pc.Kicker, Modifier.padding(bottom = 18.dp), maxLines = 1) }
    if (r.channels.isEmpty() && r.movies.isEmpty() && r.series.isEmpty()) {
        item("none") {
            Column {
                T("No results for “$q”", Pc.H2, maxLines = 1)
                T("Check the spelling, or try a channel name or number.", Pc.Paragraph, Modifier.padding(top = 12.dp))
            }
        }
        return
    }
    if (r.channels.isNotEmpty()) {
        item("ch") { Head("Channels") }
        items(r.channels, key = { "c:" + it.id }) { c ->
            Res(c.name, "", c.versionsLine, modifier = Modifier.keepFocus(app, "search", c.id), onClick = { app.services.rememberSearch(q); app.playChannel(c.id, 0, null) }) {
                Dot(c.colour, 44.dp, radius = 6.dp, picture = c.logo)
            }
        }
        item("g1") { Spacer(Modifier.height(22.dp)) }
    }
    fun titles(head: String, label: String, list: List<Tile>) {
        if (list.isEmpty()) return
        item("h:$head") { Head(head) }
        items(list, key = { "t:" + it.id }) { t ->
            Res(
                t.title, listOf(label, t.caption).filter { it.isNotEmpty() }.joinToString(" · "), quals[t.id] ?: "", tall = true,
                modifier = Modifier.keepFocus(app, "search", t.id),
                onClick = { app.services.rememberSearch(q); app.open(t) },
                onLongClick = { app.tileMenu = TileMenu(t.id, t.title, t.listed) },
            ) { Dot(t.colour, 60.dp, height = 90.dp, radius = 6.dp, picture = app.picture(t.id, t.poster)) }
        }
        item("g:$head") { Spacer(Modifier.height(22.dp)) }
    }
    titles("Movies", "Movie", r.movies)
    titles("Series", "Series", r.series)
}

/** A result (.res): 72 high (112 with a poster), picture, title, second line, side note. */
@Composable
private fun Res(title: String, sub: String, side: String, tall: Boolean = false, modifier: Modifier = Modifier, onClick: () -> Unit, onLongClick: (() -> Unit)? = null, art: @Composable () -> Unit) {
    Pressable(onClick = onClick, onLongClick = onLongClick, modifier = modifier.fillMaxWidth().height(if (tall) 112.dp else 76.dp).padding(bottom = 4.dp), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill) { look ->
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            art()
            Spacer(Modifier.width(18.dp))
            Column(Modifier.weight(1f)) {
                T(title, Pc.Row, color = look.text(), maxLines = 1)
                if (sub.isNotEmpty()) T(sub, Pc.Side, color = look.sub(), maxLines = 1)
            }
            if (side.isNotEmpty()) T(side, Pc.Side, Modifier.padding(start = 16.dp), color = look.sub(), maxLines = 1)
        }
    }
}
