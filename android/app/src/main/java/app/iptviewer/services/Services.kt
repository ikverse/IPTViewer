// What the screens need beyond the Brain and the Player: providers and sign in, the sync,
// the account, settings file, posters, online state, play requests. Modelled on
// samsung/ui/services.ts. Round 2 fills it with FakeServices (the fakes); round 3 writes the
// real one by porting samsung/app/ (account.ts, providers.ts, posters.ts, backup.ts, player.ts).
package app.iptviewer.services

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.iptviewer.core.Brain
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.Id
import app.iptviewer.core.PosKey
import app.iptviewer.nav.Route
import app.iptviewer.player.Player
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.emptyFlow

enum class PlayKind { LIVE, MOVIE, EPISODE }

/**
 * What to play: a channel ([id] "st3", [version] indexes its versions), a movie ("m12",
 * [version] indexes its copies) or an episode (a position key "s3:2:5"). [category]: the Live
 * TV category it was started from (the player's Channels panel).
 */
data class PlayRequest(val kind: PlayKind, val id: String, val version: Int = 0, val category: String? = null)

/** One provider on the Providers screen. Never holds the password. */
data class ProviderInfo(
    val id: String,
    val name: String,
    /** "Active until 14 June 2027", "Can't be reached", "Checking…" (the brain's provider line) */
    val status: String,
    /** 0 neutral (checking), 1 fine, 2 a problem */
    val tone: Int,
    /** "Last synced today at 20:58", "" when never */
    val synced: String,
    val address: String,
    val username: String,
)

/** The Sign in / Edit provider form. On Edit an empty [password] keeps the saved one. */
class ProviderForm(val id: String?, val name: String, val address: String, val username: String, val password: String) {
    override fun toString() = "ProviderForm($name)"
}

/** One line of the sync screen: "Channels 26", "Series 8 of 16", "Reading names and tags Waiting". */
/** [bytes]: while its lists are arriving, how much has come so far; null when not downloading. */
data class SyncStep(val label: String, val done: Int, val total: Int, val waiting: Boolean = false, val bytes: Long? = null)

sealed interface SyncState {
    data class Running(val steps: List<SyncStep>) : SyncState
    data object Done : SyncState
    data object Expired : SyncState

    /** [message]: what went wrong, in plain words (never a login) */
    data class Failed(val message: String) : SyncState
}

/** Settings › Provider and About. */
data class SettingsInfo(
    /** "Active until 14 June 2027" */
    val account: String,
    /** "Today 20:58 · 26 channels · 32 movies · 16 series" */
    val synced: String,
    val version: String,
    /** the IPTViewer account signed in to sync (null: signed out of sync) */
    val syncEmail: String? = null,
    /** "Last synced today at 20:58", "Syncing…", "Couldn't sync", "Not synced yet" */
    val syncLine: String = "",
    /** how many titles have details, and an IMDb rating (empty: not looked up) */
    val details: List<String> = emptyList(),
)

/** Settings › Import settings, first press: the lines the file would add, or a message alone. */
data class ImportOffer(val lines: List<String>, val message: String? = null)

/** Everything the player screen needs to show and play one thing. */
data class PlayInfo(
    val request: PlayRequest,
    /** the stream address: holds the login, never shown or logged */
    val url: String,
    /** where to start (seconds), 0 from the beginning */
    val start: Double,
    /** the line above the title: "2025 · HD / SD", "1 · Sports · 4K", "Harbour Lights · Season 1 · Episode 2" */
    val kicker: String,
    val title: String,
    /** the stand-in picture's words while there is no video surface */
    val videoTitle: String,
    val colour: String,
    /** channel versions or movie copies ("FHD", "HD"); one or none: no Quality button */
    val versions: List<String>,
    val version: Int,
    /** the saved position's key (movie id or episode key); null for live */
    val key: PosKey?,
    /** the movie or series id (skip marks, My list); the channel id for live */
    val titleId: Id,
    val seriesId: Id? = null,
    val season: Int = 0,
    val episode: Int = 0,
    val channel: ChannelRow? = null,
    val category: String? = null,
    /** live: the channel's own category (the top line, the Channels panel) */
    val shelf: String? = null,
) {
    val live: Boolean get() = request.kind == PlayKind.LIVE
    override fun toString() = "PlayInfo(${request.kind} $titleId)"
}

interface Services {
    val brain: Brain
    val player: Player

    /** The app's version for Settings › About: "0.1.0". */
    val version: String

    // ----- providers and sign in

    /** Where the app opens: Providers, Sign in, Sync, Expired or Home. */
    suspend fun start(): Route

    val providers: StateFlow<List<ProviderInfo>>

    /** The provider open now (its name is the profile circle's letter). */
    val openProvider: StateFlow<ProviderInfo?>

    /** Opens a provider; where to go next: Home, the first sync, or Sign in when it has no saved login. */
    suspend fun chooseProvider(id: String): Route

    /** Sign in or Edit provider. null: done; otherwise the one error line to show. */
    suspend fun saveProvider(form: ProviderForm): String?

    suspend fun removeProvider(id: String)

    /** Sign out of the open provider: its login is forgotten, its lists and history stay. */
    suspend fun signOut()

    /** The first sync (no saved catalogue yet) or Try again, step by step, ending Done, Expired or Failed. */
    fun sync(refresh: Boolean): Flow<SyncState>

    /**
     * The refresh button and Settings › Refresh catalogue now: the catalogue is refreshed in the
     * background while the screens stay usable; it ends with a [Notice.Say]. One already running
     * (the app's own) is the refresh asked for.
     */
    fun refresh()

    /** The refresh button's look: resting, turning, then a tick or a warning sign for a moment. */
    val refreshState: StateFlow<RefreshState>

    /** The Account expired screen's sentence, with the provider's date when it gave one. */
    suspend fun expiredText(): String

    // ----- online

    val online: StateFlow<Boolean>

    /** The No internet bar: "No internet · showing the catalogue saved today at 20:58. Playback needs a connection." */
    suspend fun offlineLine(): String

    // ----- settings

    suspend fun settingsInfo(): SettingsInfo

    /** Settings › Export settings: asks where to save the file; the words to show. */
    suspend fun exportSettings(): String

    /** Settings › Import settings, first press. */
    suspend fun previewImport(): ImportOffer

    /** Settings › Import settings, second press; the words to show. */
    suspend fun importSettings(): String

    // ----- posters and pictures

    /** Posters found on TVmaze or Wikipedia for titles the provider sent none for, by id. */
    val foundPosters: StateFlow<Map<Id, String>>

    /** Ask for a poster for a title shown without one; the answer arrives in [foundPosters]. */
    fun wantPoster(id: Id)

    /** The "where I left off" picture for a position key, as an address the image loader reads; null when none. */
    fun leftOff(key: PosKey): String?

    // ----- episodes and playing

    /** Fetch a series' episode list (once) so its detail has seasons and episodes. */
    suspend fun loadEpisodes(seriesId: Id)

    /** Everything to play a request. Throws with a plain message when it cannot. */
    suspend fun play(request: PlayRequest): PlayInfo

    /** Grab the picture on screen now and keep it as the left-off picture of [key]. */
    suspend fun keepFrame(key: PosKey)

    /**
     * A movie or series with no poster from the provider or the poster services: keep the picture
     * on screen now as its poster, as the PC does (a frame about 10% in).
     */
    suspend fun keepPosterFrame(titleId: Id) {}

    /** The video surface the player draws under its controls; null: the screen draws a stand-in. */
    val videoSurface: (@Composable (Modifier) -> Unit)?

    // ----- search

    /** Recent searches, newest first (at most 8). */
    val recentSearches: StateFlow<List<String>>

    fun rememberSearch(query: String)
    fun forgetSearches()

    // ----- Live TV › Matches (docs/matches.md)

    /** Goes up whenever the saved schedule or a team logo changes: Matches loads again. */
    val matchesVersion: StateFlow<Int> get() = NO_MATCHES

    /** Matches is drawn with this competition filter: look up the logos its cards lack. */
    fun matchesShown(filter: String) {}

    /** Try again, or Settings › Matches turned on: the schedule now. */
    fun matchesNow() {}

    /** A team logo as the image loader reads it (a kept file); null until it is downloaded. */
    fun teamLogo(url: String): String? = null

    // ----- the IPTViewer account (2026-12-19, not in the mockup; docs/account-sync.md)

    /** Sign in to the IPTViewer account (or [create] it). null: done; otherwise the words to show. */
    suspend fun accountSignIn(email: String, password: String, create: Boolean): String? = "Sync is not available here."

    /** Forgot password?: the reset email. Whether it went, and the words to show. */
    suspend fun accountForgot(email: String): Pair<Boolean, String> = false to "Sync is not available here."

    /** The signed-in account's email (null: signed out of sync). */
    val accountEmail: String? get() = null

    /** Settings › Sync now. */
    fun syncNow() {}

    /** Settings › Sign out of sync: the saved pass goes; the lists stay. */
    suspend fun accountSignOut() {}

    /** Goes up whenever a sync starts or ends or the account changes: Settings draws again. */
    val accountVersion: StateFlow<Int> get() = NO_MATCHES

    /** Goes up when the look-up of missing details starts or ends: Settings › About draws again. */
    val detailsVersion: StateFlow<Int> get() = NO_MATCHES

    // ----- what happens in the background

    /** The app's screens, once there are any. */
    var screens: Screens?
        get() = null
        set(_) {}

    /** The account found expired, or the catalogue refreshed in the background. */
    val notices: Flow<Notice> get() = emptyFlow()
}

/** After a refresh: where ids of the lists before are now (null: gone). */
typealias Moved = suspend (List<Id>) -> List<Id?>

/** What a refresh in the background needs of the screens ([AppState]). */
interface Screens {
    /** the player is open: the lists must stay as they are */
    val playing: Boolean

    /**
     * Replaces the lists with [work] (null from it: they are as they were), then every open page
     * and list follows its titles. A title opened meanwhile waits for it.
     */
    suspend fun replaceLists(work: suspend () -> Moved?)
}

/** Something the app learns in the background and the screens react to. */
sealed interface Notice {
    /** the open provider's account has ended: the Account expired screen */
    data object Expired : Notice

    /** My list, favourites or the watch history came from another device: the screens load again */
    data object CatalogueChanged : Notice

    /** years, genres, … or IMDb ratings were found: the badges now, the rest with [AppState.takeDetails] */
    data object DetailsFound : Notice

    /** words to show for a moment (the end of a refresh the user asked for) */
    data class Say(val text: String) : Notice
}

private val NO_MATCHES = MutableStateFlow(0)
