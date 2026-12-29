// The app's root: picks the layout from the window's width, puts the bottom bar (or the side
// bar on a wide window) around the screen of the moment, draws what is open over it, and keeps
// everything clear of a hinge that separates the window.
package app.iptviewer

import android.os.Bundle
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import app.iptviewer.ui.focus.LocalMouse
import app.iptviewer.ui.layout.PcStage
import app.iptviewer.wide.PcProfileMenu
import app.iptviewer.wide.PcTopBar
import androidx.compose.ui.unit.dp
import app.iptviewer.core.Lists
import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.screens.AccountScreen
import app.iptviewer.screens.DetailScreen
import app.iptviewer.screens.ExpiredScreen
import app.iptviewer.screens.HomeScreen
import app.iptviewer.screens.LibraryScreen
import app.iptviewer.screens.LiveScreen
import app.iptviewer.screens.MyListScreen
import app.iptviewer.screens.PlayerScreen
import app.iptviewer.screens.ProvidersScreen
import app.iptviewer.screens.SearchScreen
import app.iptviewer.screens.SettingsScreen
import app.iptviewer.screens.SignInScreen
import app.iptviewer.screens.SyncScreen
import app.iptviewer.services.Notice
import app.iptviewer.services.Services
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.CinemaTheme
import app.iptviewer.ui.Ic
import app.iptviewer.ui.components.BottomBar
import app.iptviewer.ui.components.ConfirmBox
import app.iptviewer.ui.components.IconButton
import app.iptviewer.ui.components.LocalBadges
import app.iptviewer.ui.components.Logo
import app.iptviewer.ui.components.OfflineBar
import app.iptviewer.ui.components.OptionItem
import app.iptviewer.ui.components.ProfileCircle
import app.iptviewer.ui.components.RefreshCircle
import app.iptviewer.ui.components.ProfileMenu
import app.iptviewer.ui.components.Sheet
import app.iptviewer.ui.components.SheetHead
import app.iptviewer.ui.components.ToastView
import app.iptviewer.ui.layout.LocalWindow
import app.iptviewer.ui.layout.Posture
import app.iptviewer.ui.layout.Window
import app.iptviewer.ui.layout.widthClassOf

private class Kept(val bundle: Bundle?) {
    var app: AppState? = null
}

/**
 * The whole app. [posture] comes from the window's fold information; [onState] lets the
 * pictures and tests reach the app's state.
 */
@Composable
fun App(services: Services, posture: Posture = Posture.Flat, exit: () -> Unit = {}, window: WindowControl = WindowControl.None, updater: app.iptviewer.services.Updater? = null, onState: (AppState) -> Unit = {}) {
    val scope = rememberCoroutineScope()
    val kept = rememberSaveable(saver = Saver<Kept, Bundle>(save = { it.app?.save() ?: Bundle() }, restore = { Kept(it) })) { Kept(null) }
    val savedNav = kept.bundle?.getStringArrayList("nav")
    val app = remember {
        AppState(services, Navigator.restore(savedNav) ?: Navigator(listOf(Route.Home)), scope, exit).also {
            it.restore(kept.bundle)
            it.windowControl = window
            it.updater = updater
            kept.app = it
        }
    }
    androidx.compose.runtime.DisposableEffect(app) { onDispose { if (services.screens === app) services.screens = null } }
    var started by remember { mutableStateOf(savedNav != null) }
    LaunchedEffect(Unit) {
        onState(app)
        if (!started) {
            app.nav.reset(services.start())
            started = true
        }
        app.loadTextSize()
    }
    LaunchedEffect(Unit) { services.foundPosters.collect { app.foundPosters = it } }
    LaunchedEffect(Unit) {
        services.notices.collect { n ->
            when (n) {
                Notice.Expired -> if (app.nav.current !is Route.Player) app.nav.reset(Route.Expired)
                Notice.CatalogueChanged -> app.changed()
                Notice.DetailsFound -> app.detailsFound()
                is Notice.Say -> if (app.nav.current !is Route.Player) app.showToast(n.text)
            }
        }
    }

    // looked-up details go into the lists when the screen changes
    LaunchedEffect(app.nav.current) { app.takeDetails() }

    BoxWithConstraints(
        Modifier.fillMaxSize().background(Cinema.Ground).pointerInput(Unit) {
            // a mouse or touchpad, or a finger: hover and the tile buttons follow it
            awaitPointerEventScope {
                while (true) {
                    val e = awaitPointerEvent(PointerEventPass.Initial)
                    when (e.changes.firstOrNull()?.type) {
                        PointerType.Mouse -> if (!app.mouse) app.mouse = true
                        PointerType.Touch, PointerType.Stylus -> if (app.mouse) app.mouse = false
                        else -> Unit
                    }
                }
            }
        },
    ) {
        val window = Window(widthClassOf(maxWidth.value), maxWidth.value, maxHeight.value, posture)
        CompositionLocalProvider(LocalWindow provides window, LocalMouse provides app.mouse, LocalBadges provides app) {
            CinemaTheme(app.textSize) {
                if (!started) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Logo() }
                } else {
                    BackHandler { app.back() }
                    HingeSafe(posture, app.nav.current is Route.Player) { Frame(app) }
                }
            }
        }
    }
}

/**
 * Keeps the app off a hinge that separates the window: a hinge down the middle gets the app on
 * its start side; a fold across it (tabletop) gets the app above it, except the player, which
 * puts its video above and its controls below by itself.
 */
@Composable
private fun HingeSafe(posture: Posture, player: Boolean, content: @Composable () -> Unit) {
    val movable = remember { movableContentOf(content) }
    val d = LocalDensity.current
    val v = posture.verticalGap
    val h = posture.horizontalGap
    when {
        v != null -> Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(with(d) { v.left.toDp() }).fillMaxHeight()) { movable() }
            Spacer(Modifier.width(with(d) { v.width.toDp() }))
        }
        h != null && !player -> Column(Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxWidth().height(with(d) { h.top.toDp() })) { movable() }
        }
        else -> movable()
    }
}

/** The bar (bottom or side), the screen, and what is open over it. */
@Composable
private fun Frame(app: AppState) {
    val route = app.nav.current
    val window = LocalWindow.current
    val online by app.services.online.collectAsState()
    val offlineLine by produceState("", online) { if (!online) value = app.services.offlineLine() }
    val holder = rememberSaveableStateHolder()
    val key = "${app.nav.stack.size}:${app.pageKey(route)}"
    val showBar = route.bar
    val showOffline = !online && route !is Route.Player && offlineLine.isNotEmpty()
    val stage = window.wide && !route.bare

    Box(
        Modifier.fillMaxSize().onPreviewKeyEvent {
            if (it.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            when {
                // Esc leaves full screen first, then is Back, as on the PC
                it.key == Key.Escape && route !is Route.Player -> { if (!app.windowControl.leave()) app.back(); true }
                // "/" opens Search from the screens without a field to type in
                it.key == Key.Slash && searchFrom(route) -> { app.nav.go(Route.Search); true }
                else -> false
            }
        }.onKeyEvent {
            // Backspace is Back, as on the PC, when no field took it (the player has its own).
            // Only a fresh press: Backspace held down in Search clears the text and stays there.
            if (it.type == KeyEventType.KeyDown && it.key == Key.Backspace && route !is Route.Player) {
                if (route !is Route.Search || it.nativeKeyEvent.repeatCount == 0) app.back()
                true
            } else false
        },
    ) {
        val screen: @Composable () -> Unit = { holder.SaveableStateProvider(key) { Screen(route, app) } }
        if (stage) {
            // the PC's layout, zoomed to the window: its top bar over the screen, no side or bottom bar
            Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
                if (showOffline) OfflineBar(offlineLine)
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    PcStage(maxWidth.value, maxHeight.value) {
                        Box(Modifier.fillMaxSize()) {
                            screen()
                            PcTopBar(app, route, solid = if (route == Route.Home) app.homeScrolled else route !is Route.Detail)
                            if (app.profileOpen) PcProfileMenu(app.profileItems(), { app.profileOpen = false })
                        }
                    }
                }
            }
        } else {
            // room for the on-screen keyboard too, so a field being typed in stays above it
            val pad = if (route is Route.Player) Modifier else Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)).imePadding()
            Column(Modifier.fillMaxSize().then(pad)) {
                if (showOffline) OfflineBar(offlineLine)
                Box(Modifier.weight(1f).fillMaxWidth()) { screen() }
                if (showBar) BottomBar(route.tab, { app.nav.tab(it) }, Modifier.navigationBarsPadding())
            }
        }

        app.tileMenu?.let { m ->
            Sheet(onDismiss = { app.tileMenu = null }, wide = window.wide) {
                SheetHead(m.title)
                if (m.recentChannel) {
                    OptionItem(if (m.listed) "Remove from favourites" else "Add to favourites", { app.tileMenu = null; app.toggleFavourite(m.id, !m.listed) })
                    OptionItem("Remove from Continue watching live TV", { app.askRemoveRecentChannel(m.id, m.title) })
                } else {
                    OptionItem(if (m.listed) "Remove from my list" else "Add to my list", { app.tileMenu = null; app.toggleList(m.id, !m.listed) })
                    if (m.continueKey != null) OptionItem("Remove from Continue watching", { app.askRemoveContinue(m.continueKey, m.title) })
                    OptionItem("Open", { app.tileMenu = null; app.openId(m.id) })
                }
            }
        }
        app.channelMenu?.let { m ->
            Sheet(onDismiss = { app.channelMenu = null }, wide = window.wide) {
                SheetHead(m.name)
                m.versions.forEachIndexed { i, v ->
                    OptionItem("Play $v", { app.channelMenu = null; app.playChannel(m.id, i, m.category) }, side = if (i == 0) "Best" else "")
                }
                OptionItem(if (m.fav) "Remove from favourites" else "Add to favourites", { app.channelMenu = null; app.toggleFavourite(m.id, !m.fav) })
            }
        }
        if (app.profileOpen && !stage) ProfileMenu(app.profileItems(), { app.profileOpen = false })
        app.confirm?.let { c -> ConfirmBox(c.title, c.text, c.yes, c.onYes) { app.confirm = null } }
        ToastView(app.toast, bottom = if (showBar && !window.wide) 80.dp else 24.dp, top = if (route is Route.Player) 136.dp else null)
    }
}

@Composable
private fun Screen(route: Route, app: AppState) {
    when (route) {
        Route.Home -> HomeScreen(app)
        Route.Live -> LiveScreen(app)
        Route.Movies -> LibraryScreen(app, Lists.MOVIES)
        Route.Series -> LibraryScreen(app, Lists.SERIES)
        Route.Providers -> ProvidersScreen(app)
        is Route.SignIn -> SignInScreen(app, route)
        Route.Account -> AccountScreen(app)
        is Route.Sync -> SyncScreen(app, route)
        Route.Expired -> ExpiredScreen(app)
        is Route.Detail -> DetailScreen(app, route.id)
        Route.MyList -> MyListScreen(app)
        Route.Search -> SearchScreen(app)
        Route.Settings -> SettingsScreen(app)
        is Route.Player -> PlayerScreen(app, route.request)
    }
}

/** The header's end: Search, the refresh button (the PC's, not in the mockup) and the profile circle. */
@Composable
fun RowScope.TopActions(app: AppState) {
    val open by app.services.openProvider.collectAsState()
    val refresh by app.services.refreshState.collectAsState()
    IconButton(Ic.Search, "Search", { app.nav.go(Route.Search) })
    RefreshCircle(refresh, { app.services.refresh() })
    ProfileCircle(open?.name ?: "", { app.profileOpen = true })
}

/** The screens where "/" opens Search (none of them has a field to type in). */
fun searchFrom(route: Route): Boolean = route is Route.TabRoute || route is Route.Detail || route == Route.MyList || route == Route.Settings

/** Screens with a single column of content keep it readable on a wide window. */
fun Modifier.readable(): Modifier = this.widthIn(max = 760.dp)
