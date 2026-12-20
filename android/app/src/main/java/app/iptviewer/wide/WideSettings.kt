// Settings in the wide layout, as the PC has it: the list 940 wide on the left and, with a
// keyboard attached, the player's keyboard shortcuts beside it (under it on a narrow window).
package app.iptviewer.wide

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.T
import app.iptviewer.ui.W600
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalStage

/** A line of Settings: a section heading, or a row (no [onClick]: it only tells). */
sealed interface SRow {
    data class Head(val text: String) : SRow
    data class Item(val title: String, val value: String, val onClick: (() -> Unit)?, val strong: Boolean = false, val sub: String = "") : SRow
}

/** The keys the player knows, as the PC lists them in Settings. */
val SHORTCUTS = listOf(
    "Space or K" to "Play / pause",
    "← →" to "Back / forward 10 seconds",
    "↑ ↓" to "Volume",
    "M" to "Mute",
    "F" to "Full screen (in a window)",
    "S or A" to "Subtitles and audio",
    "C" to "Channel list (live)",
    "N" to "Next episode",
    "I" to "Skip intro",
    "O" to "Skip outro / next episode",
    "0 – 9" to "Jump to 0% – 90%",
    "/" to "Search",
    "Esc" to "Leave full screen, then Back",
    "Backspace" to "Back",
)

@Composable
fun WideSettings(rows: List<SRow>, keys: Boolean) {
    val st = LocalStage.current
    val m = st.margin
    // beside the list when there is room for both (940 + 120 + 600)
    val beside = keys && st.width - 2 * m >= 1660f
    Row(Modifier.fillMaxSize().padding(start = m.dp, end = m.dp)) {
        LazyColumn(Modifier.widthIn(max = 940.dp).fillMaxWidth(), state = rememberLazyListState(), contentPadding = PaddingValues(top = 108.dp, bottom = 40.dp)) {
            item("h1") { T("Settings", Pc.H1, maxLines = 1) }
            for ((i, r) in rows.withIndex()) item(i) {
                when (r) {
                    is SRow.Head -> T(r.text, Pc.Head, Modifier.padding(top = 22.dp, bottom = 8.dp), maxLines = 1)
                    is SRow.Item -> SettingRow(r)
                }
            }
            if (keys && !beside) {
                item("kh") { T("Keyboard shortcuts", Pc.Head, Modifier.padding(top = 22.dp, bottom = 8.dp), maxLines = 1) }
                item("kl") { Keys() }
            }
        }
        if (beside) {
            Column(Modifier.padding(start = 120.dp, top = 108.dp + 64.dp).verticalScroll(rememberScrollState())) {
                T("Keyboard shortcuts", Pc.Head, Modifier.padding(top = 22.dp, bottom = 8.dp), maxLines = 1)
                Keys()
            }
        }
    }
}

@Composable
private fun Keys() {
    Column {
        for ((k, w) in SHORTCUTS) Row(Modifier.height(44.dp), verticalAlignment = Alignment.CenterVertically) {
            T(k, Pc.Body.copy(fontWeight = W600), Modifier.width(210.dp), maxLines = 1)
            T(w, Pc.Body.copy(color = Cinema.Muted), maxLines = 1)
        }
    }
}

/** A row (.srow): 68 high; its value or what pressing does at the end. */
@Composable
private fun SettingRow(r: SRow.Item) {
    val content: @Composable (Boolean) -> Unit = { focused ->
        Row(Modifier.fillMaxSize().padding(horizontal = 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                T(r.title, Pc.Row, color = if (focused) Cinema.FocusText else if (r.onClick != null) Cinema.Text else Cinema.Muted, maxLines = 1)
                // a second line under the title (Settings › Matches)
                if (r.sub.isNotEmpty()) T(r.sub, Pc.Small, color = if (focused) Cinema.FocusSub else Cinema.Dim, maxLines = 1)
            }
            if (r.value.isNotEmpty()) T(
                r.value, Pc.Side.copy(fontWeight = if (r.strong) W600 else Pc.Side.fontWeight),
                Modifier.padding(start = 16.dp),
                color = if (focused) Cinema.FocusSub else if (r.strong) Cinema.CoralText else Cinema.Muted, maxLines = 1,
            )
        }
    }
    val onClick = r.onClick
    val h = if (r.sub.isEmpty()) 68.dp else 92.dp
    if (onClick == null) Box(Modifier.fillMaxWidth().height(h)) { content(false) }
    else Pressable(onClick = onClick, modifier = Modifier.fillMaxWidth().height(maxOf(h, tap())), shape = RoundedCornerShape(8.dp), look = FocusLook.Fill) { look -> content(look.focused) }
}
