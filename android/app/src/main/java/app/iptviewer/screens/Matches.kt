// Live TV › Matches (docs/matches.md, as the PC has it): beIN's football matches as cards,
// with the competition filters above them, under the headings Live now, Today, Tomorrow and
// each later day; times in Egypt time. A card plays its channel (its first one); a match on
// several of the provider's channels has a button for each. Wide windows: three cards to a
// row in place of the channel list and preview; the phone: one card to a row.
package app.iptviewer.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.core.MatchCard
import app.iptviewer.core.MatchesView
import app.iptviewer.core.nowSeconds
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W600
import app.iptviewer.ui.W700
import app.iptviewer.ui.W800
import app.iptviewer.ui.components.Picture
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.wide.Pc
import kotlinx.coroutines.delay

/** PC and Android ask for a week of matches; the Samsung TV for 3 days. */
const val MATCH_DAYS = 7

/** The Matches view for a filter: worked out again each minute and whenever the schedule or a logo changes. */
@Composable
fun rememberMatches(app: AppState, filter: String): MatchesView {
    val version by app.services.matchesVersion.collectAsState()
    var minute by remember { mutableLongStateOf(nowSeconds() / 60) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(15_000)
            minute = nowSeconds() / 60
        }
    }
    val v by produceState(MatchesView(), filter, version, minute) {
        value = runCatching { app.brain.matchesView(filter, nowSeconds(), MATCH_DAYS) }.getOrDefault(MatchesView("failed", "Couldn't load the match schedule."))
    }
    LaunchedEffect(v.filter, v.groups.size, version) { if (v.state == "ok") app.services.matchesShown(v.filter) }
    return v
}

/** "5 live" beside Matches, "" when nothing is live. */
fun liveLabel(v: MatchesView?): String = if (v != null && v.live > 0) "${v.live} live" else ""

/** Wide windows: the filters, then the cards three to a row. */
@Composable
fun WideMatches(app: AppState, v: MatchesView) {
    Column(Modifier.fillMaxSize()) {
        Filters(app, v, wide = true)
        if (v.stale.isNotEmpty()) T(v.stale, Pc.Small, Modifier.padding(top = 8.dp), maxLines = 1)
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 16.dp)) {
            val w = (maxWidth - 48.dp) / 3
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 40.dp)) {
                if (v.state != "ok") item("msg") { Message(app, v, wide = true) }
                for (g in v.groups) {
                    item("h:" + g.title) { T(g.title, Pc.H2.copy(fontSize = 24.sp), Modifier.padding(top = 8.dp, bottom = 14.dp), maxLines = 1) }
                    items(g.cards.chunked(3), key = { r -> "r:" + r.first().id }) { r ->
                        // every card in a row as high as the tallest (one with channel buttons), as on the PC
                        Row(Modifier.padding(bottom = 24.dp).height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                            for (c in r) Card(app, c, Modifier.width(w).fillMaxHeight(), wide = true)
                        }
                    }
                }
            }
        }
    }
}

/** The phone: the filters, then one card to a row. */
@Composable
fun PhoneMatches(app: AppState, v: MatchesView) {
    Column(Modifier.fillMaxSize()) {
        Filters(app, v, wide = false)
        if (v.stale.isNotEmpty()) T(v.stale, Type.SmallDim, Modifier.padding(start = 16.dp, top = 4.dp), maxLines = 1)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 24.dp)) {
            if (v.state != "ok") item("msg") { Message(app, v, wide = false) }
            for (g in v.groups) {
                item("h:" + g.title) { T(g.title, Type.Row, Modifier.padding(start = 4.dp, top = 10.dp, bottom = 8.dp), maxLines = 1) }
                items(g.cards, key = { it.id }) { c -> Card(app, c, Modifier.fillMaxWidth().padding(bottom = 10.dp), wide = false) }
            }
        }
    }
}

@Composable
private fun Filters(app: AppState, v: MatchesView, wide: Boolean) {
    if (v.filters.size <= 1) return
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = if (wide) 0.dp else 8.dp),
        horizontalArrangement = Arrangement.spacedBy(if (wide) 8.dp else 4.dp),
    ) {
        for (f in v.filters) {
            val on = f == v.filter
            Pressable(
                onClick = { app.matchesFilter = f },
                modifier = Modifier.height(if (wide) 48.dp else 36.dp),
                shape = RoundedCornerShape(8.dp), base = if (on) Cinema.On else Cinema.Surface, look = FocusLook.Fill,
                contentAlignment = Alignment.Center,
            ) { look ->
                T(f, if (wide) Pc.Nav.copy(fontWeight = W600) else Type.Tab, Modifier.padding(horizontal = if (wide) 18.dp else 12.dp), color = look.text(if (on) Cinema.Text else Cinema.Muted), maxLines = 1)
            }
        }
    }
}

@Composable
private fun Message(app: AppState, v: MatchesView, wide: Boolean) {
    Column(Modifier.padding(top = if (wide) 24.dp else 16.dp, start = if (wide) 0.dp else 4.dp)) {
        T(v.message, if (wide) Pc.Paragraph else Type.Body.copy(color = Cinema.Muted))
        if (v.state == "failed") {
            Pressable(
                onClick = { app.services.matchesNow() },
                modifier = Modifier.padding(top = 20.dp).height(if (wide) 56.dp else 44.dp),
                shape = RoundedCornerShape(9.dp), base = Cinema.Surface, look = FocusLook.Fill, contentAlignment = Alignment.Center,
            ) { look -> T("Try again", if (wide) Pc.Button else Type.Button, Modifier.padding(horizontal = 24.dp), color = look.text(), maxLines = 1) }
        }
    }
}

/**
 * One card, on the surface colour with 12 dp corners: the competition and LIVE (or the time),
 * the two teams with their logos (or initials), then the channel and a note under a thin line.
 * White when highlighted, as every button.
 */
@Composable
private fun Card(app: AppState, c: MatchCard, modifier: Modifier, wide: Boolean) {
    val many = c.channels.size > 1
    val s = if (wide) 1f else 0.62f
    fun d(x: Int): Dp = (x * s).dp
    val small = if (wide) Pc.Small else Type.Small
    val name = if (wide) Pc.Body.copy(fontWeight = W700) else Type.Row.copy(fontWeight = W700)
    Column(modifier.background(Cinema.Surface, RoundedCornerShape(d(12)))) {
        Pressable(
            onClick = { c.channels.firstOrNull()?.let { app.playChannel(it.id, 0, null) } },
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(d(12)), look = FocusLook.Fill,
        ) { look ->
            Column(Modifier.padding(start = d(20), end = d(20), top = d(20), bottom = if (many) d(8) else 0.dp)) {
                Row(Modifier.height(d(28)), verticalAlignment = Alignment.CenterVertically) {
                    T(c.competition, small.copy(color = Cinema.Muted), Modifier.weight(1f), color = look.sub(Cinema.Muted), maxLines = 1)
                    if (c.live) {
                        Box(Modifier.background(Cinema.LiveRed, RoundedCornerShape(6.dp)).padding(horizontal = 10.dp, vertical = 3.dp)) {
                            T("LIVE", TextStyle(fontSize = (15 * s).coerceAtLeast(11f).sp, fontWeight = W800, color = Color.White), maxLines = 1)
                        }
                    } else {
                        T(c.time, (if (wide) Pc.Body else Type.Row).copy(fontSize = (26 * s).coerceAtLeast(16f).sp, fontWeight = W800), color = look.text(), maxLines = 1)
                    }
                }
                Team(app, c.home, c.homeLogo, c.homeInitials, name, look.focused, Modifier.padding(top = d(10)), s)
                Team(app, c.away, c.awayLogo, c.awayInitials, name, look.focused, Modifier.padding(top = d(4)), s)
                Box(Modifier.padding(top = d(10)).fillMaxWidth().height(1.dp).background(if (look.focused) Color(0xFFD0D0D6) else Color(0xFF2A2A32)))
                if (!many) Row(Modifier.height(d(39)).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    val ch = c.channels.firstOrNull()?.let { "▶ " + it.name } ?: ""
                    T(ch, small.copy(fontWeight = W600, color = Cinema.Text), Modifier.weight(1f), color = look.text(), maxLines = 1)
                    val note = c.note.ifEmpty { if (c.channels.isNotEmpty()) "OK opens the channel" else "" }
                    T(note, small, color = look.sub(Cinema.Dim), maxLines = 1, align = TextAlign.Right)
                }
            }
        }
        // a match on several of the channels: a button for each
        if (many) Row(Modifier.padding(start = d(20), end = d(20), bottom = d(10)).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (ch in c.channels) {
                Pressable(
                    onClick = { app.playChannel(ch.id, 0, null) },
                    modifier = Modifier.height(if (wide) 36.dp else 32.dp),
                    shape = RoundedCornerShape(6.dp), base = Color(0xFF2B2B33), look = FocusLook.Fill, contentAlignment = Alignment.Center,
                ) { look -> T("▶ " + ch.name, small.copy(fontWeight = W600), Modifier.padding(horizontal = 12.dp), color = look.text(), maxLines = 1) }
            }
        }
    }
}

/** A team line: the logo (36) or the initials in a grey circle, then the name in bold. */
@Composable
private fun Team(app: AppState, name: String, logo: String, initials: String, style: TextStyle, dark: Boolean, modifier: Modifier, s: Float) {
    val file = if (logo.isEmpty()) null else app.services.teamLogo(logo)
    Row(modifier.height((44 * s).dp), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size((36 * s).coerceAtLeast(26f).dp).background(if (file != null) Color.Transparent else if (dark) Color(0xFFD9D9DE) else Color(0xFF2B2B33), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (file != null) Picture(file, Modifier.fillMaxSize(), fit = true)
            else T(initials, TextStyle(fontSize = (14 * s).coerceAtLeast(10f).sp, fontWeight = W700, color = if (dark) Cinema.Ground else Cinema.Muted), maxLines = 1)
        }
        T(name, style, Modifier.padding(start = (14 * s).dp).weight(1f), color = if (dark) Cinema.FocusText else Cinema.Text, maxLines = 1)
    }
}
