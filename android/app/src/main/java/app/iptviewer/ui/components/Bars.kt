// The bottom bar (the big screen's top bar moved to the thumb), the side bar it becomes on a
// wide window, the tab row (categories, seasons) and the filter row with its sliding values.
package app.iptviewer.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.core.FacetValue
import app.iptviewer.core.FilterInfo
import app.iptviewer.nav.Tab
import app.iptviewer.state.FilterRowState
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.W800
import app.iptviewer.ui.Type
import app.iptviewer.ui.W400
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable

fun Tab.icon(): Ic = when (this) {
    Tab.HOME -> Ic.Home
    Tab.LIVE -> Ic.Tv
    Tab.MOVIES -> Ic.Film
    Tab.SERIES -> Ic.Series
}

/** A coral bar drawn inside an edge (CSS `box-shadow: inset 0 3px #FF5A3C`). */
fun Modifier.edgeBar(on: Boolean, edge: Edge, width: Dp = 3.dp, color: Color = Cinema.Coral): Modifier = if (!on) this else drawWithContent {
    drawContent()
    val w = width.toPx()
    when (edge) {
        Edge.TOP -> drawRect(color, Offset.Zero, Size(size.width, w))
        Edge.BOTTOM -> drawRect(color, Offset(0f, size.height - w), Size(size.width, w))
        Edge.START -> drawRect(color, Offset.Zero, Size(w, size.height))
    }
}

enum class Edge { TOP, BOTTOM, START }

/** The phone's bottom bar: Home, Live TV, Movies, Series; 64 dp tall. */
@Composable
fun BottomBar(current: Tab?, onTab: (Tab) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().background(Cinema.Ground)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(Cinema.Line))
        Row(Modifier.fillMaxWidth().height(63.dp)) {
            for (t in Tab.entries) {
                val on = t == current
                Pressable(
                    onClick = { onTab(t) },
                    modifier = Modifier.weight(1f).fillMaxHeight().edgeBar(on, Edge.TOP),
                    shape = RoundedCornerShape(0.dp),
                    look = FocusLook.Fill,
                    contentAlignment = Alignment.Center,
                ) { look ->
                    val c = look.text(if (on) Cinema.Text else Cinema.Dim)
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Icon(t.icon(), c, 22.dp)
                        T(t.label, Type.Nav, color = c, maxLines = 1)
                    }
                }
            }
        }
    }
}

/** On a wide window the bottom bar becomes this side bar: the same four places, down the start edge. */
@Composable
fun SideBar(current: Tab?, onTab: (Tab) -> Unit, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxHeight().background(Cinema.Ground)) {
        Column(
            Modifier.width(88.dp).fillMaxHeight().padding(top = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            // the app icon's mark: IPT with the coral V
            T(
                androidx.compose.ui.text.buildAnnotatedString {
                    append("IPT")
                    pushStyle(androidx.compose.ui.text.SpanStyle(color = Cinema.Coral)); append("V"); pop()
                },
                Type.Logo.copy(fontSize = 18.sp, fontWeight = W800),
                maxLines = 1,
            )
            Box(Modifier.height(16.dp))
            for (t in Tab.entries) {
                val on = t == current
                Pressable(
                    onClick = { onTab(t) },
                    modifier = Modifier.fillMaxWidth().height(64.dp).edgeBar(on, Edge.START),
                    shape = RoundedCornerShape(0.dp),
                    look = FocusLook.Fill,
                    contentAlignment = Alignment.Center,
                ) { look ->
                    val c = look.text(if (on) Cinema.Text else Cinema.Dim)
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Icon(t.icon(), c, 22.dp)
                        T(t.label, Type.Nav, color = c, maxLines = 1)
                    }
                }
            }
        }
        Box(Modifier.width(1.dp).fillMaxHeight().background(Cinema.Line))
    }
}

/** One tab (.tab): 38 dp, coral line under the chosen one. */
@Composable
fun TabItem(text: String, on: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, side: String = "") {
    Pressable(
        onClick = onClick,
        modifier = modifier.height(38.dp).edgeBar(on, Edge.BOTTOM),
        shape = if (on) RoundedCornerShape(topStart = 8.dp, topEnd = 8.dp) else RoundedCornerShape(8.dp),
        look = FocusLook.Fill,
        contentAlignment = Alignment.Center,
    ) { look ->
        Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            T(text, Type.Tab, color = look.text(if (on) Cinema.Text else Cinema.Muted), maxLines = 1)
            if (side.isNotEmpty()) T(side, Type.Small, Modifier.padding(start = 7.dp), color = look.sub(Cinema.Dim), maxLines = 1)
        }
    }
}

/** A row of tabs that scrolls sideways (.tabs): categories, seasons. */
@Composable
fun TabsRow(items: List<String>, current: String, onPick: (String) -> Unit, modifier: Modifier = Modifier, sides: List<String> = emptyList()) {
    Row(
        modifier.fillMaxWidth().height(46.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        items.forEachIndexed { i, it -> TabItem(it, it == current, { onPick(it) }, side = sides.getOrNull(i) ?: "") }
    }
}

/** A filter tab (.filters .tab): 36 dp on the panel colour; chosen: lighter; open: coral line under. */
@Composable
private fun FilterTab(text: String, chosen: Boolean, open: Boolean, onClick: () -> Unit, count: String = "") {
    Pressable(
        onClick = onClick,
        modifier = Modifier.height(36.dp).edgeBar(open, Edge.BOTTOM),
        shape = RoundedCornerShape(8.dp),
        base = if (chosen) Cinema.On else Cinema.Surface,
        look = FocusLook.Fill,
        contentAlignment = Alignment.Center,
    ) { look ->
        Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            T(text, Type.Tab, color = look.text(if (chosen) Cinema.Text else Cinema.Muted), maxLines = 1)
            if (count.isNotEmpty()) T(count, Type.Small.copy(fontWeight = W400), Modifier.padding(start = 7.dp), color = look.sub(Cinema.Dim), maxLines = 1)
        }
    }
}

/**
 * The filter names, and under them, while one is open, a second row with its values and
 * counts ("Other" last, as the brain orders them) that slides in.
 */
@Composable
fun FilterRow(
    state: FilterRowState,
    filters: List<FilterInfo>,
    values: List<FacetValue>,
    onChanged: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (filters.isEmpty()) return
    Column(modifier.fillMaxWidth().padding(top = 4.dp)) {
        Row(
            Modifier.fillMaxWidth().height(46.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (f in filters) FilterTab(FilterRowState.label(f), f.value != null, state.open == f.facet, { state.press(f.facet) })
            if (state.chosen.isNotEmpty()) FilterTab("Clear filters", false, false, { state.clear(); onChanged() })
        }
        AnimatedVisibility(
            visible = state.open != null,
            enter = expandVertically(tween(220)) + fadeIn(tween(220)) + slideInVertically(tween(220)) { -it / 4 },
            exit = shrinkVertically(tween(150)) + fadeOut(tween(150)),
        ) {
            val facet = state.open ?: return@AnimatedVisibility
            val cur = state.chosen[facet]
            Row(
                Modifier.fillMaxWidth().padding(top = 6.dp).height(46.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                FilterTab("All", cur == null, false, { state.choose(facet, null); onChanged() })
                for (v in values) {
                    FilterTab(FilterRowState.valueLabel(v.value, v.label), cur == v.value, false, { state.choose(facet, v.value); onChanged() }, count = v.count.toString())
                }
            }
        }
    }
}

/** The thin count line under the filters: "42 of 120". */
@Composable
fun CountLine(text: String, modifier: Modifier = Modifier) {
    T(text, Type.Num, modifier.padding(start = 16.dp, end = 16.dp, top = 10.dp), maxLines = 1)
}
