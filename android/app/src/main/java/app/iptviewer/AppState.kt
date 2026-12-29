// What the whole app holds while it runs: where it is (the Navigator), the open overlays, the
// filters chosen on each list, the Live TV category, the text size, the toast. It lives in the
// activity's composition, which folding, turning and split-screen never restart; the parts
// that are cheap to keep (where the app is, the Live TV category, the search words) are also
// saved for when the system ends the app in the background.
package app.iptviewer

import kotlinx.coroutines.withContext
import kotlinx.coroutines.CompletableDeferred
import app.iptviewer.services.Screens
import app.iptviewer.services.Moved
import android.os.Bundle
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.iptviewer.core.Id
import app.iptviewer.core.Lists
import app.iptviewer.core.PosKey
import app.iptviewer.core.SettingKeys
import app.iptviewer.core.Tile
import app.iptviewer.core.TitleKind
import app.iptviewer.core.nowSeconds
import app.iptviewer.nav.BackResult
import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.services.Services
import app.iptviewer.state.FilterRowState
import app.iptviewer.ui.TextSize
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The long-press menu of a tile: My list, and Remove from Continue watching on those tiles. With
 * [recentChannel], a Continue watching live TV channel: favourites and Remove from that row.
 */
data class TileMenu(val id: Id, val title: String, val listed: Boolean, val continueKey: PosKey? = null, val recentChannel: Boolean = false)

/**
 * Full screen for a resizable (freeform) window: Samsung DeX, a Chromebook, desktop windows.
 * [available] is false in a normal full-window app, where F does nothing.
 */
interface WindowControl {
    val available: Boolean
    val fullScreen: Boolean
    fun toggle()

    /** Esc: leaves full screen; false when it was not on. */
    fun leave(): Boolean = if (fullScreen) { toggle(); true } else false

    object None : WindowControl {
        override val available = false
        override val fullScreen = false
        override fun toggle() = Unit
    }
}

/** A question with a yes and a no. */
data class Confirm(val title: String, val text: String, val yes: String, val onYes: () -> Unit)

/** The version picker of a channel (long press in Live TV). */
data class ChannelMenu(val id: Id, val name: String, val versions: List<String>, val fav: Boolean, val category: String?)

@Stable
class AppState(
    val services: Services,
    val nav: Navigator,
    val scope: CoroutineScope,
    /** leaves the app (Back twice on Home) */
    private val exit: () -> Unit = {},
) : Screens {
    val brain get() = services.brain

    /** Bumped after anything that changes what screens show (My list, history, sync): they load again. */
    var changes by mutableIntStateOf(0)
        private set

    fun changed() {
        changes++
    }

    // ------------------------------------------------------------------ a refresh in the background

    /** Goes up when a refresh changed the lists: the ids are new, the lists are read again. */
    var lists by mutableIntStateOf(0)
        private set

    /** Goes up after every refresh, also one that found nothing new: Home, title pages and Settings load again. */
    var refreshes by mutableIntStateOf(0)
        private set

    /** the lists are being replaced now; done with where the ids went */
    @Volatile
    private var swap: CompletableDeferred<Moved?>? = null
    private var moved: Moved? = null

    /** the tile, row or episode with the keys' focus ("place|id"), and the one to give it back to after a refresh */
    var focused: String? = null
    var refocus by mutableStateOf<String?>(null)

    /** the title pages open during a refresh keep their place on the screen under their new id */
    private var pages: Map<Id, String> = emptyMap()

    init {
        services.screens = this
    }

    override val playing: Boolean get() = nav.stack.lastOrNull() is Route.Player

    override suspend fun replaceLists(work: suspend () -> Moved?) {
        val done = CompletableDeferred<Moved?>()
        swap = done
        var m: Moved? = null
        try {
            m = work()
            // on the screens' own thread
            withContext(scope.coroutineContext.minusKey(Job)) {
                if (m != null) follow(m)
                refreshes++
            }
        } finally {
            swap = null
            done.complete(m)
        }
    }

    private suspend fun follow(m: Moved) {
        moved = m
        val open = nav.stack.filterIsInstance<Route.Detail>().map { it.id }.distinct()
        val spot = focused
        val back = returnTo
        val ids = runCatching { m(open + listOf(spot?.substringAfter('|') ?: "", back ?: "")) }.getOrNull() ?: List(open.size + 2) { null }
        val to = open.zip(ids).toMap()
        // menus name their title by the old id
        tileMenu = null
        channelMenu = null
        confirm = null
        pages = open.mapNotNull { o -> to[o]?.let { it to pageKey(Route.Detail(o)) } }.toMap()
        lists++
        nav.follow(to)
        returnTo = ids[open.size + 1]
        refocus = ids[open.size]?.let { spot!!.substringBefore('|') + "|" + it }
    }

    /** What a screen's own state (its scroll place, its season) is kept under. */
    fun pageKey(route: Route): String = when {
        route !is Route.Detail -> route.encode()
        else -> pages[route.id] ?: "detail|$lists|${route.id}"
    }

    /** Where an id of the lists before the last refresh is now; null when it is gone. */
    suspend fun nowAt(id: Id): Id? = moved?.let { m -> runCatching { m(listOf(id)).firstOrNull() }.getOrNull() }

    /** Opens a title or channel; while the lists are being replaced, once they are in, at its new id. */
    private fun whenIn(id: Id, open: (Id) -> Unit) {
        val wait = swap ?: return open(id)
        val from = nav.current
        scope.launch {
            val m = wait.await()
            val to = if (m == null) id else runCatching { m(listOf(id)).firstOrNull() }.getOrNull() ?: return@launch
            if (nav.current::class == from::class) open(to)
        }
    }

    /** Goes up when IMDb ratings arrive while the app is open: tiles without one ask for it. */
    var badges by mutableIntStateOf(0)
        private set

    /** Goes up when looked-up details went into the lists: the filters are read again. */
    var detailsIn by mutableIntStateOf(0)
        private set
    private var detailsWait = false

    /**
     * Details found while the app is open (years, genres, …) change filters and Home's rows. They
     * go into the lists when the screen showing them is left or a filter is opened, as on the PC.
     */
    suspend fun detailsFound() {
        badges++
        detailsWait = true
        if (nav.current !in LISTS) takeDetails()
    }

    /** Puts them in now, if any wait. [again]: the screens load again. */
    suspend fun takeDetails(again: Boolean = true) {
        if (!detailsWait) return
        detailsWait = false
        runCatching { brain.detailsFill() }
        detailsIn++
        if (again) changed()
    }

    var textSize by mutableStateOf(TextSize.MEDIUM)

    var toast by mutableStateOf<String?>(null)
        private set
    private var toastJob: Job? = null

    var tileMenu by mutableStateOf<TileMenu?>(null)
    var channelMenu by mutableStateOf<ChannelMenu?>(null)
    var confirm by mutableStateOf<Confirm?>(null)
    var profileOpen by mutableStateOf(false)

    /** Wide Home is scrolled from its top: its top bar turns solid, as on the PC. */
    var homeScrolled by mutableStateOf(false)

    /** Live TV's category ("Favourites", "All" or a shelf). */
    var liveCategory by mutableStateOf("Favourites")

    /** Live TV › Matches: the competition filter ("All"). */
    var matchesFilter by mutableStateOf("All")

    /** Sign in's message after a failed first download (shown under the fields, as on the PC) */
    var signInError by mutableStateOf("")

    var searchQuery by mutableStateOf("")

    /** Posters found on TVmaze or Wikipedia, by id (follows [Services.foundPosters], so tiles redraw when one arrives). */
    var foundPosters by mutableStateOf<Map<Id, String>>(emptyMap())

    /** The filters of each list, kept while moving around the app. */
    val filters = mapOf(Lists.LIVE to FilterRowState(), Lists.MOVIES to FilterRowState(), Lists.SERIES to FilterRowState())

    /** The player screen's model while it is open (the pictures and tests open its panels). */
    var player: app.iptviewer.playback.PlayerModel? = null

    /** The last pointer was a mouse (see LocalMouse). */
    var mouse by mutableStateOf(false)

    /**
     * The title whose page Back just left: the list it was opened from puts the keys' focus
     * back on its poster (the scroll place and the filters are kept anyway).
     */
    var returnTo by mutableStateOf<Id?>(null)

    /** Full screen in a resizable window (F, Esc); null where the app cannot have it. */
    var windowControl: WindowControl = WindowControl.None

    /** Auto update (not in the mockup, 2026-12-21); null in the pictures and tests. */
    var updater: app.iptviewer.services.Updater? = null

    /** The banner movie shown on Home, kept when coming back. */
    var bannerPage by mutableIntStateOf(0)

    private var lastBackAt = 0L

    fun showToast(text: String) {
        toastJob?.cancel()
        toast = text
        toastJob = scope.launch {
            delay(1800)
            toast = null
        }
    }

    /** Reads the Text size setting (at the start, after a change or an import). */
    suspend fun loadTextSize() {
        val s = runCatching { brain.settings() }.getOrNull() ?: return
        textSize = TextSize.of(s.firstOrNull { it.key == SettingKeys.TEXT_SIZE }?.value)
    }

    // ------------------------------------------------------------------ going places

    fun open(tile: Tile) = openId(tile.id)
    fun openId(id: Id) = whenIn(id) { nav.go(Route.Detail(it)) }

    fun play(request: PlayRequest) = whenIn(request.id) { nav.go(Route.Player(request.copy(id = it))) }

    fun playMovie(id: Id) = play(PlayRequest(PlayKind.MOVIE, id))
    fun playEpisode(key: PosKey) = play(PlayRequest(PlayKind.EPISODE, key))
    fun playChannel(id: Id, version: Int = 0, category: String? = null) = play(PlayRequest(PlayKind.LIVE, id, version, category))

    /** A Continue watching tile plays from where it was left. */
    fun playKey(key: PosKey) = if (key.contains(':')) playEpisode(key) else playMovie(key)

    /** The poster to show for a title: the provider's, else one found (asked for here). */
    fun picture(id: Id, poster: String): String {
        if (poster.isNotEmpty()) return poster
        val found = foundPosters[id]
        if (found == null) services.wantPoster(id)
        return found ?: ""
    }

    /** Back: closes what is open first, then the screen. */
    fun back() {
        (nav.current as? Route.Detail)?.let { if (confirm == null && tileMenu == null && channelMenu == null && !profileOpen) returnTo = it.id }
        when {
            confirm != null -> confirm = null
            tileMenu != null -> tileMenu = null
            channelMenu != null -> channelMenu = null
            profileOpen -> profileOpen = false
            else -> when (nav.back()) {
                BackResult.MOVED -> Unit
                BackResult.EXIT -> exit()
                BackResult.EXIT_ASK -> {
                    val now = System.currentTimeMillis()
                    if (now - lastBackAt < 2000) exit() else showToast("Press Back again to exit")
                    lastBackAt = now
                }
            }
        }
    }

    // ------------------------------------------------------------------ actions on titles

    fun toggleList(id: Id, on: Boolean) {
        scope.launch {
            runCatching { brain.setInMyList(id, on, nowSeconds()) }.onSuccess {
                showToast(if (it) "Added to My list" else "Removed from My list")
                changed()
            }
        }
    }

    /** A tile's heart: on My list, or off it. */
    fun heart(id: Id, listed: Boolean) = toggleList(id, !listed)

    fun askRemoveContinue(key: PosKey, title: String) {
        tileMenu = null
        confirm = Confirm("Remove from Continue watching?", title, "Remove") {
            confirm = null
            scope.launch {
                runCatching { brain.removeFromContinue(key) }
                showToast("Removed from Continue watching")
                changed()
            }
        }
    }

    fun askRemoveRecentChannel(id: Id, name: String) {
        tileMenu = null
        confirm = Confirm("Remove from Continue watching live TV?", name, "Remove") {
            confirm = null
            scope.launch {
                runCatching { brain.removeRecentChannel(id) }
                showToast("Removed from Continue watching live TV")
                changed()
            }
        }
    }

    fun toggleFavourite(id: Id, on: Boolean) {
        scope.launch {
            runCatching { brain.setFavourite(id, on, nowSeconds()) }.onSuccess {
                showToast(if (it) "Added to favourites" else "Removed from favourites")
                changed()
            }
        }
    }

    // ------------------------------------------------------------------ the profile menu

    fun profileItems(): List<Pair<String, () -> Unit>> = listOf(
        "My list" to { profileOpen = false; nav.go(Route.MyList) },
        "Settings" to { profileOpen = false; nav.go(Route.Settings) },
        "Switch provider" to { profileOpen = false; nav.reset(Route.Providers) },
        "Sign out" to {
            profileOpen = false
            scope.launch {
                services.signOut()
                showToast("Signed out")
                nav.reset(Route.Providers)
            }
        },
    )

    fun kindOf(id: Id): TitleKind = if (id.startsWith("s") && !id.startsWith("st")) TitleKind.SERIES else TitleKind.MOVIE

    // ------------------------------------------------------------------ saving across process death

    fun save(): Bundle = Bundle().apply {
        putStringArrayList("nav", nav.save())
        putString("live", liveCategory)
        putString("q", searchQuery)
    }

    fun restore(b: Bundle?) {
        if (b == null) return
        b.getString("live")?.let { liveCategory = it }
        b.getString("q")?.let { searchQuery = it }
    }

    private companion object {
        /** The screens that show lists of titles. */
        val LISTS = setOf(Route.Home, Route.Movies, Route.Series, Route.MyList, Route.Search)
    }
}
