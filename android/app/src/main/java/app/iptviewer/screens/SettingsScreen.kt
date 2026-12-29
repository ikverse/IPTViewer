// Settings (redesigned 2026-12-22), as on the PC (pc/crates/ui/ui/screens/settings.slint): the
// categories, each with its icon, and the open one's panel of large controls: switches for on and
// off, pills for choices, tiles for the provider's numbers. Wide windows show both side by side:
// the arrows open each category they reach, Right or Enter goes into its panel, Left or Back
// returns. A phone's width shows the categories first and one panel per page (mockup/phone.html).
// The two Clear actions ask for a second press; Export / Import use the system's file picker.
package app.iptviewer.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.core.Setting
import app.iptviewer.core.SettingKeys
import app.iptviewer.nav.Route
import app.iptviewer.readable
import app.iptviewer.services.RealServices
import app.iptviewer.services.SettingsInfo
import app.iptviewer.services.updateState
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Fonts
import app.iptviewer.ui.T
import app.iptviewer.ui.W400
import app.iptviewer.ui.W600
import app.iptviewer.ui.W800
import app.iptviewer.ui.components.Header
import app.iptviewer.ui.focus.FocusFirst
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.focus.keyboardAttached
import app.iptviewer.ui.focus.keyboardMode
import app.iptviewer.ui.layout.LocalStage
import app.iptviewer.ui.layout.LocalWindow
import app.iptviewer.wide.Pc
import app.iptviewer.wide.SHORTCUTS
import app.iptviewer.wide.tap
import java.util.Locale
import kotlinx.coroutines.launch

/** The icons: the PC's own drawings, 24×24. */
private enum class SIcon(path: String) {
    Account("M16 8A4 4 0 1 1 8 8A4 4 0 1 1 16 8ZM4 20.5C4 16.5 7.5 15 12 15C16.5 15 20 16.5 20 20.5"),
    Provider("M5 4H19A1.5 1.5 0 0 1 20.5 5.5V9.5A1.5 1.5 0 0 1 19 11H5A1.5 1.5 0 0 1 3.5 9.5V5.5A1.5 1.5 0 0 1 5 4ZM5 13H19A1.5 1.5 0 0 1 20.5 14.5V18.5A1.5 1.5 0 0 1 19 20H5A1.5 1.5 0 0 1 3.5 18.5V14.5A1.5 1.5 0 0 1 5 13ZM7.5 7.5H7.6M7.5 16.5H7.6"),
    Display("M3 19L8.5 5L14 19M5 14.5H12M21 12V19M21 15.5A3 3 0 1 1 15 15.5A3 3 0 1 1 21 15.5Z"),
    Live("M5 5H19A2 2 0 0 1 21 7V15A2 2 0 0 1 19 17H5A2 2 0 0 1 3 15V7A2 2 0 0 1 5 5ZM8 21H16"),
    Playback("M7 4.5L19 12L7 19.5Z"),
    Library("M3.5 6.5A1.5 1.5 0 0 1 5 5H9.5L12 8H19A1.5 1.5 0 0 1 20.5 9.5V17.5A1.5 1.5 0 0 1 19 19H5A1.5 1.5 0 0 1 3.5 17.5Z"),
    Shortcuts("M4 6H20A1.5 1.5 0 0 1 21.5 7.5V16.5A1.5 1.5 0 0 1 20 18H4A1.5 1.5 0 0 1 2.5 16.5V7.5A1.5 1.5 0 0 1 4 6ZM6.5 10H6.6M10 10H10.1M14 10H14.1M17.5 10H17.6M8 14H16"),
    About("M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12ZM12 11V16M12 7.8V7.9"),
    Refresh("M20 11A8.1 8.1 0 0 0 4.5 9M4 5V9H8M4 13A8.1 8.1 0 0 0 19.5 15M20 19V15H16"),
    SignOut("M14 5H6A1.5 1.5 0 0 0 4.5 6.5V17.5A1.5 1.5 0 0 0 6 19H14M10 12H21M17.5 8.5L21 12L17.5 15.5"),
    Clear("M4 7H20M9 7V4H15V7M6 7L7 20H17L18 7M10 11V16M14 11V16"),
    Export("M12 15V4M7.5 8.5L12 4L16.5 8.5M4 15V20H20V15"),
    Import("M12 4V15M7.5 10.5L12 15L16.5 10.5M4 15V20H20V15"),
    Chevron("M9 6L15 12L9 18");

    val vector: ImageVector by lazy {
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).addPath(
            pathData = addPathNodes(path), stroke = SolidColor(Color.Black), strokeLineWidth = 2f,
            strokeLineJoin = StrokeJoin.Round, strokeLineCap = StrokeCap.Round,
        ).build()
    }
}

@Composable
private fun SIconView(ic: SIcon, color: Color, size: Dp) {
    Image(rememberVectorPainter(ic.vector), null, Modifier.size(size), colorFilter = ColorFilter.tint(color))
}

/** The categories, in the PC's order. */
private enum class Cat(val title: String, val icon: SIcon) {
    ACCOUNT("Account", SIcon.Account),
    PROVIDER("Provider", SIcon.Provider),
    DISPLAY("Display", SIcon.Display),
    LIVE("Live TV", SIcon.Live),
    PLAYBACK("Playback", SIcon.Playback),
    LIBRARY("Library", SIcon.Library),

    /** only while a keyboard is attached */
    SHORTCUTS("Shortcuts", SIcon.Shortcuts),
    ABOUT("About", SIcon.About),
}

private enum class End { TEXT, SWITCH, PILL }

/** A line of a panel. */
private sealed interface Line {
    /** the provider's state, with its dot */
    data class State(val text: String) : Line

    /** the library's numbers */
    data class Tiles(val tiles: List<Pair<String, String>>) : Line
    data class Info(val title: String, val value: String = "", val small: Boolean = false) : Line
    data class Press(val title: String, val value: String, val onClick: () -> Unit, val icon: SIcon? = null, val end: End = End.TEXT, val sub: String = "") : Line
    data object Keys : Line
}

/** The sizes of one layout: the PC's pixels on wide windows, the phone mockup's on a phone. */
private class Sizes(
    val rowText: TextStyle, val sideText: TextStyle, val subText: TextStyle, val number: TextStyle,
    val row: Dp, val pad: Dp, val icon: Dp, val iconGap: Dp, val gap: Dp, val ground: Color,
    val switchW: Dp, val switchH: Dp, val pill: Dp, val sideMax: Dp, val dot: Dp, val tile: Dp, val tilePad: Dp,
)

private fun style(size: Int, line: Int, weight: FontWeight, color: Color = Cinema.Text) =
    TextStyle(fontFamily = Fonts.Manrope, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, color = color)

private val RowGround = Color(0xFF23232B)
private val CapGround = Color(0xFF3A3A45)
private val SwitchOff = Color(0xFF4A4A55)

private val WIDE = Sizes(
    rowText = style(28, 38, W600), sideText = style(24, 32, W400, Cinema.Soft), subText = style(22, 30, W400, Cinema.Soft), number = style(44, 56, W800),
    row = 84.dp, pad = 24.dp, icon = 28.dp, iconGap = 18.dp, gap = 10.dp, ground = RowGround,
    switchW = 72.dp, switchH = 40.dp, pill = 48.dp, sideMax = 520.dp, dot = 16.dp, tile = 132.dp, tilePad = 24.dp,
)
private val PHONE = Sizes(
    rowText = style(17, 22, W600), sideText = style(14, 18, W400, Cinema.Soft), subText = style(14, 18, W400, Cinema.Soft), number = style(22, 28, W800),
    row = 60.dp, pad = 16.dp, icon = 24.dp, iconGap = 14.dp, gap = 8.dp, ground = Cinema.Surface,
    switchW = 52.dp, switchH = 30.dp, pill = 34.dp, sideMax = 140.dp, dot = 12.dp, tile = 76.dp, tilePad = 12.dp,
)

/** "Today 20:58 · 26 channels · 32 movies · 16 series" → "Last synced today at 20:58". */
private fun syncedText(synced: String): String {
    val label = synced.substringBefore(" · ")
    return if (label == "Never") "Last synced never" else RealServices.syncedLine(label)
}

/** … → 26, 32 and 16 with their names; empty before the first sync. */
private fun tiles(synced: String): List<Pair<String, String>> =
    synced.split(" · ").drop(1).mapNotNull { part ->
        val n = part.substringBefore(' ').toIntOrNull() ?: return@mapNotNull null
        String.format(Locale.US, "%,d", n) to part.substringAfter(' ').replaceFirstChar { it.uppercase() }
    }

@Composable
fun SettingsScreen(app: AppState) {
    var version by remember { mutableIntStateOf(0) }
    // a sync started or ended, or the account changed: the rows follow
    val accountVersion by app.services.accountVersion.collectAsState()
    val detailsVersion by app.services.detailsVersion.collectAsState()
    val info by produceState<SettingsInfo?>(null, version, app.changes, app.refreshes, accountVersion, detailsVersion) { value = runCatching { app.services.settingsInfo() }.getOrNull() }
    val settings by produceState(emptyList<Setting>(), version, app.changes) { value = runCatching { app.brain.settings() }.getOrDefault(emptyList()) }
    var confirm by remember { mutableStateOf("") }
    var importLines by remember { mutableStateOf<List<String>?>(null) }
    val update = updateState(app.updater)
    val scope = rememberCoroutineScope()
    fun value(k: String) = settings.firstOrNull { it.key == k }?.value ?: ""
    fun title(k: String, fallback: String) = settings.firstOrNull { it.key == k }?.title ?: fallback

    fun cycle(k: String) {
        confirm = ""
        importLines = null
        scope.launch {
            runCatching { app.brain.cycleSetting(k) }
            if (k == SettingKeys.TEXT_SIZE) app.loadTextSize()
            // Matches turned on: the schedule now; on or off, Live TV loads again
            if (k == SettingKeys.MATCHES) {
                if (value(k) == "Off") app.services.matchesNow()
                app.changed()
            }
            version++
        }
    }

    fun clear(what: String) {
        importLines = null
        if (confirm != what) {
            confirm = what
            return
        }
        confirm = ""
        scope.launch {
            if (what == "history") app.brain.clearHistory() else app.brain.clearAllMarks()
            app.showToast(if (what == "history") "Watch history cleared" else "Skip marks cleared")
            app.changed()
        }
    }

    /** What a category's panel shows. */
    fun lines(cat: Cat): List<Line> = buildList {
        fun info(t: String, v: String = "", small: Boolean = false) = add(Line.Info(t, v, small))
        fun press(icon: SIcon, t: String, v: String, onClick: () -> Unit) = add(Line.Press(t, v, onClick, icon))
        fun setting(k: String, fallback: String, end: End, or: String = "", sub: String = "") = add(Line.Press(title(k, fallback), value(k).ifEmpty { or }, { cycle(k) }, end = end, sub = sub))
        when (cat) {
            // the IPTViewer account (not in the mockup, 2026-12-19), first as on the PC
            Cat.ACCOUNT -> {
                val syncEmail = info?.syncEmail
                if (syncEmail != null) {
                    info("Signed in as", syncEmail)
                    info(info?.syncLine ?: "")
                    press(SIcon.Refresh, "Sync now", "") { confirm = ""; app.services.syncNow() }
                    press(SIcon.SignOut, "Sign out of sync", if (confirm == "account") "Press again to sign out" else "") {
                        importLines = null
                        if (confirm != "account") {
                            confirm = "account"
                        } else {
                            confirm = ""
                            scope.launch {
                                app.services.accountSignOut()
                                app.showToast("Signed out of sync")
                            }
                        }
                    }
                } else {
                    press(SIcon.Refresh, "Sync across devices", "Off") { confirm = ""; app.nav.go(Route.Account) }
                }
            }
            Cat.PROVIDER -> {
                val synced = info?.synced ?: ""
                add(Line.State(info?.account ?: ""))
                tiles(synced).takeIf { it.isNotEmpty() }?.let { add(Line.Tiles(it)) }
                press(SIcon.Refresh, "Refresh catalogue now", if (synced.isEmpty()) "" else syncedText(synced)) { app.services.refresh() }
                press(SIcon.Provider, "Switch provider", "") { app.nav.reset(Route.Providers) }
                press(SIcon.SignOut, "Sign out", "") {
                    scope.launch {
                        app.services.signOut()
                        app.showToast("Signed out")
                        app.nav.reset(Route.Providers)
                    }
                }
            }
            Cat.DISPLAY -> setting(SettingKeys.TEXT_SIZE, "Text size", End.PILL, or = "Medium")
            // Live TV › Matches on or off (as the PC has it, 2026-12-18)
            Cat.LIVE -> setting(SettingKeys.MATCHES, "Matches", End.SWITCH, or = "On", sub = "Football matches on beIN, in Live TV")
            Cat.PLAYBACK -> {
                setting(SettingKeys.AUTOSKIP, "Skip intro automatically", End.SWITCH)
                setting(SettingKeys.AUDIO, "Preferred audio", End.PILL)
                setting(SettingKeys.SUBS, "Subtitles by default", End.PILL)
            }
            Cat.LIBRARY -> {
                press(SIcon.Clear, "Clear watch history", if (confirm == "history") "Press again to clear" else "") { clear("history") }
                press(SIcon.Clear, "Clear skip marks", if (confirm == "marks") "Press again to clear" else "") { clear("marks") }
                press(SIcon.Export, "Export settings", "To a file") {
                    confirm = ""
                    importLines = null
                    scope.launch { app.showToast(app.services.exportSettings()) }
                }
                val offered = importLines
                if (offered == null) {
                    press(SIcon.Import, "Import settings", "From a file") {
                        confirm = ""
                        scope.launch {
                            val offer = app.services.previewImport()
                            if (offer.message != null) app.showToast(offer.message) else importLines = offer.lines
                        }
                    }
                } else {
                    press(SIcon.Import, "Import settings", "Press again to import") {
                        importLines = null
                        scope.launch {
                            app.showToast(app.services.importSettings())
                            app.loadTextSize()
                            app.changed()
                            version++
                        }
                    }
                    for (l in offered) info(l, small = true)
                }
            }
            Cat.SHORTCUTS -> add(Line.Keys)
            Cat.ABOUT -> {
                info("Version", info?.version ?: "")
                // auto update (not in the mockup, 2026-12-21), as on the PC
                app.updater?.let { u ->
                    val ready = update.ready
                    if (ready != null) press(SIcon.Refresh, "Install update", "Version $ready is ready") { u.press(app::showToast) }
                    else press(SIcon.Refresh, "Check for updates", update.line) { u.press(app::showToast) }
                }
                info?.details?.takeIf { it.size == 2 }?.let { (known, rated) ->
                    info("Movie and series details", known)
                    info("IMDb ratings", rated)
                }
                info("Series posters and details from TVmaze.com (CC BY-SA)")
                // the words IMDb asks for (its ratings, and which of two titles is meant): two
                // rows, as one would be cut short
                info("Information courtesy of IMDb (https://www.imdb.com).")
                info("Used with permission.")
            }
        }
    }

    val keys = keyboardAttached()
    val cats = Cat.entries.filter { it != Cat.SHORTCUTS || keys }
    /** the open category; none: a phone shows the list, a wide window the first one */
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    val cat = cats.firstOrNull { it.name == open }
    fun openCat(c: Cat?) {
        if (open == c?.name) return
        open = c?.name
        confirm = ""
        importLines = null
    }

    if (LocalWindow.current.wide) WideSettings(app, cats, cat ?: Cat.ACCOUNT, ::openCat, ::lines)
    else PhoneSettings(app, cats, cat, ::openCat, ::lines)
}

/** Back (also Esc and Backspace) first tries this screen's own step. */
@Composable
private fun StepBack(app: AppState, step: () -> Boolean) {
    val now by rememberUpdatedState(step)
    DisposableEffect(app) {
        val mine = { now() }
        app.nav.stepBack = mine
        onDispose { if (app.nav.stepBack === mine) app.nav.stepBack = null }
    }
}

// ------------------------------------------------------------------ a phone's width

@Composable
private fun PhoneSettings(app: AppState, cats: List<Cat>, cat: Cat?, openCat: (Cat?) -> Unit, lines: (Cat) -> List<Line>) {
    val first = remember { FocusRequester() }
    var last by rememberSaveable { mutableStateOf(Cat.ACCOUNT.name) }
    StepBack(app) { if (cat != null) { openCat(null); true } else false }
    FocusFirst(first, cat)
    Column(Modifier.fillMaxSize()) {
        Header(cat?.title ?: "Settings", onBack = { app.back() })
        // each page keeps its own place
        val scroll = androidx.compose.runtime.key(cat) { rememberScrollState() }
        Column(Modifier.fillMaxSize().verticalScroll(scroll)) {
            Column(Modifier.readable().fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (cat == null) {
                    for (c in cats) Pressable(
                        onClick = { last = c.name; openCat(c) }, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(12.dp), base = Cinema.Surface,
                        focusRequester = if (c.name == last) first else null,
                    ) { look ->
                        Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                            SIconView(c.icon, look.text(Cinema.Coral), 24.dp)
                            T(c.title, PHONE.rowText, Modifier.weight(1f).padding(horizontal = 16.dp), color = look.text(), maxLines = 1)
                            SIconView(SIcon.Chevron, look.sub(), 20.dp)
                        }
                    }
                } else {
                    PanelLines(lines(cat), PHONE, first, back = null, twoColumns = false)
                }
            }
        }
    }
}

// ------------------------------------------------------------------ wide windows (PC pixels)

@Composable
private fun WideSettings(app: AppState, cats: List<Cat>, cat: Cat, openCat: (Cat?) -> Unit, lines: (Cat) -> List<Line>) {
    val st = LocalStage.current
    val m = st.margin
    val kb = keyboardMode()
    val catFocus = remember { Cat.entries.associateWith { FocusRequester() } }
    val first = remember { FocusRequester() }
    var inPanel by remember { mutableStateOf(false) }
    val shown = lines(cat)
    val enter = if (shown.any { it is Line.Press }) first else FocusRequester.Cancel
    StepBack(app) { if (kb && inPanel) { catFocus.getValue(cat).requestFocus(); true } else false }
    FocusFirst(catFocus.getValue(cat))
    Column(Modifier.fillMaxSize().padding(start = m.dp, end = m.dp, top = 108.dp)) {
        T("Settings", Pc.H1, maxLines = 1)
        Row(Modifier.fillMaxSize().padding(top = 20.dp)) {
            Column(Modifier.width(340.dp).verticalScroll(rememberScrollState()).padding(bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (c in cats) {
                    val on = c == cat
                    Pressable(
                        onClick = { if (on && kb && enter == first) first.requestFocus() else openCat(c) },
                        modifier = Modifier.fillMaxWidth()
                            .focusProperties { right = enter; if (c == cats.last()) down = FocusRequester.Cancel }
                            // the keys open each category they reach; the mouse and a finger open one with a press
                            .onFocusChanged { if (it.isFocused && kb) openCat(c) },
                        shape = RoundedCornerShape(12.dp), base = if (on) Cinema.Track else Color.Transparent, look = FocusLook.Fill, focusRequester = catFocus.getValue(c),
                    ) { look ->
                        Row(Modifier.fillMaxWidth().heightIn(min = maxOf(64.dp, tap())).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                            SIconView(c.icon, look.text(if (on) Cinema.Coral else Cinema.Muted), 28.dp)
                            T(c.title, style(26, 34, W600), Modifier.padding(start = 18.dp), color = look.text(if (on) Cinema.Text else Cinema.Soft), maxLines = 1)
                        }
                    }
                }
            }
            val panelWidth = minOf(1240f, st.width - 2 * m - 372f)
            val scroll = androidx.compose.runtime.key(cat) { rememberScrollState() }
            Box(Modifier.padding(start = 32.dp, bottom = 40.dp).width(panelWidth.dp).onFocusChanged { inPanel = it.hasFocus }) {
                Column(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Cinema.Surface).verticalScroll(scroll).padding(28.dp),
                    verticalArrangement = Arrangement.spacedBy(WIDE.gap),
                ) {
                    T(cat.title, style(38, 52, W800), Modifier.padding(start = 8.dp, bottom = 6.dp), maxLines = 1)
                    PanelLines(shown, WIDE, first, back = catFocus.getValue(cat), twoColumns = panelWidth >= 1100f)
                }
            }
        }
    }
}

// ------------------------------------------------------------------ the panel's lines

/** [back]: where Left goes (wide windows); Up and Down stay inside the panel then. */
@Composable
private fun PanelLines(lines: List<Line>, z: Sizes, first: FocusRequester, back: FocusRequester?, twoColumns: Boolean) {
    val firstPress = lines.indexOfFirst { it is Line.Press }
    val lastPress = lines.indexOfLast { it is Line.Press }
    for ((i, l) in lines.withIndex()) when (l) {
        is Line.State -> Row(Modifier.heightIn(min = z.dot * 3).padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(z.dot).background(if (l.text.startsWith("Active")) Cinema.Ok else Cinema.Waiting, CircleShape))
            T(l.text, z.rowText, Modifier.padding(start = z.dot), maxLines = 2)
        }
        is Line.Tiles -> Row(Modifier.fillMaxWidth().padding(bottom = z.gap), horizontalArrangement = Arrangement.spacedBy(z.gap)) {
            for ((n, name) in l.tiles) Column(
                Modifier.weight(1f).heightIn(min = z.tile).background(z.ground, RoundedCornerShape(12.dp)).padding(horizontal = z.tilePad, vertical = 12.dp),
                verticalArrangement = Arrangement.Center,
            ) {
                T(n, z.number, maxLines = 1)
                T(name, z.sideText, maxLines = 1)
            }
        }
        is Line.Info -> Row(Modifier.fillMaxWidth().heightIn(min = if (l.small) z.row / 2 else z.row).padding(horizontal = z.pad), verticalAlignment = Alignment.CenterVertically) {
            T(l.title, if (l.small) z.sideText else z.rowText.copy(fontWeight = W400), Modifier.weight(1f))
            if (l.value.isNotEmpty()) T(l.value, z.sideText, Modifier.padding(start = 16.dp).widthIn(max = z.sideMax), align = TextAlign.Right)
        }
        is Line.Press -> PressLine(
            l, z, if (i == firstPress) first else null,
            if (back == null) Modifier else Modifier.focusProperties {
                left = back
                right = FocusRequester.Cancel
                if (i == firstPress) up = FocusRequester.Cancel
                if (i == lastPress) down = FocusRequester.Cancel
            },
        )
        Line.Keys -> if (twoColumns) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(32.dp)) {
            for (half in SHORTCUTS.chunked((SHORTCUTS.size + 1) / 2)) Column(Modifier.weight(1f)) { for ((k, w) in half) KeyLine(k, w, z) }
        } else Column { for ((k, w) in SHORTCUTS) KeyLine(k, w, z) }
    }
}

/** A setting or an action: its icon, its name and, at the end, a switch, a pill or a word. */
@Composable
private fun PressLine(l: Line.Press, z: Sizes, focus: FocusRequester?, modifier: Modifier) {
    val on = l.value == "On"
    var m = modifier.fillMaxWidth()
    if (l.end == End.SWITCH) m = m.semantics { role = Role.Switch; toggleableState = ToggleableState(on) }
    Pressable(onClick = l.onClick, modifier = m, shape = RoundedCornerShape(12.dp), base = z.ground, look = FocusLook.Fill, focusRequester = focus) { look ->
        Row(Modifier.fillMaxWidth().heightIn(min = z.row).padding(horizontal = z.pad, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (l.icon != null) Box(Modifier.padding(end = z.iconGap)) { SIconView(l.icon, look.text(), z.icon) }
            Column(Modifier.weight(1f)) {
                T(l.title, z.rowText, color = look.text(), maxLines = 2)
                if (l.sub.isNotEmpty()) T(l.sub, z.subText, color = look.sub(Cinema.Soft), maxLines = 2)
            }
            when (l.end) {
                End.SWITCH -> {
                    val knob = z.switchH - 8.dp
                    Box(
                        Modifier.padding(start = 16.dp).size(z.switchW, z.switchH).background(if (on) Cinema.Coral else if (look.focused) Cinema.Dim else SwitchOff, CircleShape).padding(4.dp),
                        contentAlignment = if (on) Alignment.CenterEnd else Alignment.CenterStart,
                    ) { Box(Modifier.size(knob).background(Color.White, CircleShape)) }
                }
                End.PILL -> Row(
                    Modifier.padding(start = 16.dp).heightIn(min = z.pill).background(if (look.focused) Cinema.Ground else CapGround, CircleShape).padding(start = z.pill * 0.45f, end = z.pill * 0.28f),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    T(l.value, z.sideText.copy(fontWeight = W600), color = Cinema.Text, maxLines = 1)
                    Box(Modifier.padding(start = 6.dp)) { SIconView(SIcon.Chevron, Cinema.Text, z.pill * 0.45f) }
                }
                End.TEXT -> if (l.value.isNotEmpty()) {
                    val ask = l.value.startsWith("Press again")
                    T(
                        l.value, if (ask) z.sideText.copy(fontWeight = W600) else z.sideText, Modifier.padding(start = 16.dp).widthIn(max = z.sideMax),
                        color = if (ask) (if (look.focused) Cinema.LiveRed else Cinema.CoralText) else look.sub(Cinema.Soft), maxLines = 2, align = TextAlign.Right,
                    )
                }
            }
        }
    }
}

/** A key drawn as a key cap, and what it does. */
@Composable
private fun KeyLine(key: String, what: String, z: Sizes) {
    Row(Modifier.fillMaxWidth().heightIn(min = z.row - 12.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(z.row * 2.3f)) {
            Box(Modifier.widthIn(min = z.row * 0.6f).background(CapGround, RoundedCornerShape(10.dp)).padding(horizontal = z.pad * 0.65f, vertical = 6.dp), contentAlignment = Alignment.Center) {
                T(key, z.sideText.copy(fontWeight = W600), color = Cinema.Text, maxLines = 1)
            }
        }
        T(what, z.sideText, Modifier.weight(1f), color = Cinema.Text, maxLines = 2)
    }
}
