// Where the app is: a stack of screens, kept outside the screens so it survives folding,
// unfolding, turning and split-screen (the activity is never restarted for those), and saved
// as plain text so it also survives the system ending the app in the background.
package app.iptviewer.nav

import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.mutableStateListOf
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest

/** The four places of the bottom bar (the side bar when wide). */
enum class Tab(val label: String) { HOME("Home"), LIVE("Live TV"), MOVIES("Movies"), SERIES("Series") }

sealed interface Route {
    /** Which bar item is lit on this screen (null: the bar is hidden). */
    val tab: Tab? get() = null

    /** The bar is shown on the four tab screens only, as in the phone mockup. */
    val bar: Boolean get() = this is TabRoute

    /** Screens without the bar and the header: sign in, providers, sync, expired. */
    val bare: Boolean get() = false

    fun encode(): String

    sealed class TabRoute(override val tab: Tab) : Route {
        override fun encode() = tab.name.lowercase()
    }

    data object Home : TabRoute(Tab.HOME)
    data object Live : TabRoute(Tab.LIVE)
    data object Movies : TabRoute(Tab.MOVIES)
    data object Series : TabRoute(Tab.SERIES)

    data object Providers : Route {
        override val bare = true
        override fun encode() = "providers"
    }

    /** Sign in (new provider), or Edit provider when [editId] is set. [canGoBack]: a Back button. */
    /** [retry]: the first download failed; sign in again to the provider [editId], then download. */
    /** [again]: the provider [editId] has no saved password (it came from the IPTViewer account): type it, then open it. */
    data class SignIn(val editId: String? = null, val canGoBack: Boolean = false, val retry: Boolean = false, val again: Boolean = false) : Route {
        override val bare = true
        override fun encode() = "signin|${editId ?: ""}|$canGoBack|$retry|$again"
    }

    /** The IPTViewer account: sign in, create one, the reset email (not in the mockup). */
    data object Account : Route {
        override val bare = true
        override fun encode() = "account"
    }

    /** The first sync (or Refresh catalogue now). */
    data class Sync(val refresh: Boolean = false) : Route {
        override val bare = true
        override fun encode() = "sync|$refresh"
    }

    data object Expired : Route {
        override val bare = true
        override fun encode() = "expired"
    }

    data class Detail(val id: String) : Route {
        override fun encode() = "detail|$id"
    }

    data object MyList : Route {
        override fun encode() = "mylist"
    }

    data object Search : Route {
        override fun encode() = "search"
    }

    data object Settings : Route {
        override fun encode() = "settings"
    }

    data class Player(val request: PlayRequest) : Route {
        override val bare = true
        override fun encode() = "player|${request.kind.name}|${request.id}|${request.version}|${request.category ?: ""}"
    }

    companion object {
        fun decode(s: String): Route? {
            val p = s.split('|')
            return when (p[0]) {
                "home" -> Home
                "live" -> Live
                "movies" -> Movies
                "series" -> Series
                "providers" -> Providers
                "signin" -> SignIn(p.getOrNull(1)?.ifEmpty { null }, p.getOrNull(2) == "true", p.getOrNull(3) == "true", p.getOrNull(4) == "true")
                "account" -> Account
                "sync" -> Sync(p.getOrNull(1) == "true")
                "expired" -> Expired
                "detail" -> p.getOrNull(1)?.let { Detail(it) }
                "mylist" -> MyList
                "search" -> Search
                "settings" -> Settings
                "player" -> {
                    val kind = runCatching { PlayKind.valueOf(p[1]) }.getOrNull() ?: return null
                    Player(PlayRequest(kind, p.getOrNull(2) ?: return null, p.getOrNull(3)?.toIntOrNull() ?: 0, p.getOrNull(4)?.ifEmpty { null }))
                }
                else -> null
            }
        }
    }
}

/** What Back did. */
enum class BackResult {
    /** went to the screen before */
    MOVED,

    /** on Home with nothing before it: say "Press Back again to exit" (or exit if said just now) */
    EXIT_ASK,

    /** on a first screen (Providers, first sign-in) with nothing before it: leave the app */
    EXIT,
}

/**
 * The stack of screens. Tabs start a fresh history (as the mockup's bottom bar does); the
 * screens without the bar (sign in, providers, sync, expired) replace the whole stack.
 */
class Navigator(start: List<Route> = listOf(Route.Home)) {
    val stack = mutableStateListOf<Route>().apply { addAll(start.ifEmpty { listOf(Route.Home) }) }

    val current: Route get() = stack.last()

    /** The open screen's own step back, tried first (Settings: from a category's panel back to the categories). True: it did something. */
    var stepBack: (() -> Boolean)? = null

    /** Opens a screen on top of this one. */
    fun go(route: Route) {
        if (route == current) return
        stack.add(route)
    }

    /** A bottom bar (or side bar) item: that tab, with no history behind it. */
    fun tab(tab: Tab) {
        val r = routeOf(tab)
        stack.clear()
        stack.add(r)
    }

    /** A screen that starts over: Providers, Sign in, Sync, Expired, or Home after them. */
    fun reset(route: Route) {
        stack.clear()
        stack.add(route)
    }

    /** Swaps the top screen (the player moving to another channel or episode). */
    fun replaceTop(route: Route) {
        stack[stack.lastIndex] = route
    }

    fun back(): BackResult {
        if (stepBack?.invoke() == true) return BackResult.MOVED
        if (stack.size > 1) {
            stack.removeAt(stack.lastIndex)
            return BackResult.MOVED
        }
        val now = current
        return when {
            now == Route.Home -> BackResult.EXIT_ASK
            now is Route.TabRoute -> { reset(Route.Home); BackResult.MOVED }
            else -> BackResult.EXIT
        }
    }

    /** After a refresh: the title pages under their new ids ([to]); one whose title is gone (null) closes. */
    fun follow(to: Map<String, String?>) {
        val next = stack.mapNotNull { r -> if (r is Route.Detail && r.id in to) to[r.id]?.let { Route.Detail(it) } else r }
        if (next == stack.toList()) return
        Snapshot.withMutableSnapshot {
            stack.clear()
            stack.addAll(next.ifEmpty { listOf(Route.Home) })
        }
    }

    fun save(): ArrayList<String> = ArrayList(stack.map { it.encode() })

    companion object {
        fun routeOf(tab: Tab): Route = when (tab) {
            Tab.HOME -> Route.Home
            Tab.LIVE -> Route.Live
            Tab.MOVIES -> Route.Movies
            Tab.SERIES -> Route.Series
        }

        fun restore(saved: List<String>?): Navigator? {
            // the player is not reopened by itself after the system ended the app
            val routes = saved?.mapNotNull { Route.decode(it) }.orEmpty().filter { it !is Route.Player }
            return if (routes.isEmpty()) null else Navigator(routes)
        }
    }
}
