// What the brain offers the screens: the Kotlin side of samsung/contract/brain.d.ts, one
// suspend function per call, same names. The real one is RustBrain (the shared Rust core over
// JNI); FakeBrain answers with made-up data so screens can be built without a catalogue.
package app.iptviewer.core

import kotlinx.serialization.Serializable

import java.util.TimeZone

/**
 * Why a call failed. [message] never contains the password and can be shown as it is.
 * [kind]: "parse", "invalid", "file", "no-catalogue" or "no-login" (see brain.d.ts).
 */
class BrainException(val kind: String, message: String) : Exception(message)

/** The device's offset from UTC now, in seconds (7200 for UTC+2). */
fun localTzOffset(): TzOffset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L

/** Now, in Unix seconds. */
fun nowSeconds(): Seconds = System.currentTimeMillis() / 1000L

/** What to read: the names of the packed files with details of every movie and series known to
 *  free sources (none when no title is looked up), then, after the questions, IMDb's ratings
 *  file (its address), given to the brain as "ratings". */
@Serializable
data class DetailsPlan(val files: List<String>, val ratings: String? = null)

/** A question to Wikidata or TVmaze, about titles the provider added after the packed files were
 *  made. [query]: sent as the form field `query` (POST), asking for application/sparql-results+json.
 *  [pause]: seconds to leave the service alone before it. */
@Serializable
data class DetailsQuestion(val url: String, val query: String? = null, val pause: Int = 0)

/**
 * The brain. The brain never touches the network or storage: the platform fetches what the
 * brain names and hands the text back; the brain announces what to save ([onSave]).
 *
 * Every call may throw [BrainException]. Calls run one at a time on the brain's own thread,
 * so calling from the main thread never freezes the screen.
 *
 * SAFETY: no answer, error text or saved byte contains the password, except the request
 * addresses ([requests], [episodesRequest]) and stream addresses ([liveUrl], [movieUrl],
 * [episodeUrl]), which must. Never log, show or save those.
 */
interface Brain {
    // ----- Provider

    /** Keep the login in the brain for the calls below. Call again on Switch provider. */
    suspend fun setLogin(login: Login)

    /** Forget the login (Sign out, Switch provider). */
    suspend fun clearLogin()

    /** The account check and the six list addresses. Needs [setLogin]. */
    suspend fun requests(): ProviderRequests

    /** Read the account answer. Throws "parse" when it is not an Xtream answer. */
    suspend fun readAccount(text: String, tz: TzOffset = localTzOffset()): AccountCheck

    /** The Providers screen's line for a provider. */
    suspend fun providerLine(state: ProviderState, tz: TzOffset = localTzOffset()): ProviderLine

    /** A default name for a new provider: the host of its address. */
    suspend fun hostOf(server: String): String

    /** Hide the login (plain and URL-encoded) in any text, e.g. a network error. */
    suspend fun mask(text: String): String

    // ----- Labels

    /** The top bar's clock: "Sat 12 Dec · 21:04". */
    suspend fun clockLabel(now: Seconds, tz: TzOffset = localTzOffset()): String

    /** "Today 20:58", "Yesterday 20:58", "12 December 20:58", "12 December 2025 20:58". */
    suspend fun syncedLabel(then: Seconds, now: Seconds, tz: TzOffset = localTzOffset()): String

    // ----- Catalogue

    /** Read one list answer ([ListActions]); returns how many entries it holds. Throws "parse". */
    suspend fun readList(action: String, text: String): Int

    /** Build the catalogue from the six lists read. The lists read are then let go. */
    suspend fun buildCatalogue(now: Seconds): CatalogueSummary

    /** The catalogue as bytes to save (no login inside). Throws "no-catalogue". */
    suspend fun saveCatalogue(): ByteArray

    /** Load a saved catalogue; null when the bytes are from an older or unknown format. */
    suspend fun loadCatalogue(bytes: ByteArray): CatalogueSummary?

    /** The catalogue's counts and sync time (null before one is built or loaded). */
    suspend fun summary(): CatalogueSummary?

    /**
     * Where these ids of the catalogue before the last [buildCatalogue] are now: the same title's
     * or channel's id (position keys keep their episode), null when it is gone.
     */
    suspend fun movedIds(ids: List<Id>): List<Id?>

    // ----- Browsing

    /** Home on `day`: today, in days since 1970-01-01, local (the actor of the day, the Ramadan
     * season and Top rated use it). */
    suspend fun home(day: Long): Home

    /** The Live TV categories, counted with the Live TV filters chosen. */
    suspend fun liveCategories(filters: Filters): List<LiveCategory>

    /** A page of the channels in a category ("Favourites", "All" or a shelf). */
    suspend fun channels(category: String, filters: Filters, from: Int, count: Int): Page<ChannelRow>

    /** One channel (the preview, the player). */
    suspend fun channel(id: Id): ChannelRow

    /** The filters worth offering on a list ([Lists]), with what is chosen. */
    suspend fun filters(list: String, chosen: Filters): List<FilterInfo>

    /** One filter's values; "Other" last. */
    suspend fun filterValues(list: String, facet: String, chosen: Filters): List<FacetValue>

    /** A page of the Movies or Series grid ([Lists.MOVIES] or [Lists.SERIES]). */
    suspend fun titles(list: String, chosen: Filters, from: Int, count: Int): Page<Tile>

    /** A title's detail page; for a series, [season] picks the season shown (from 1). */
    suspend fun detail(id: Id, season: Int? = null): Detail

    /** The address of a series' episode list. Contains the login. */
    suspend fun episodesRequest(id: Id): String

    /** Read a series' episode list; [detail] then has its seasons and episodes. */
    suspend fun readEpisodes(id: Id, text: String)

    /** My list: movies and series together, newest first. */
    suspend fun myList(): List<Tile>

    // ----- Search

    /** Results for a query. A newer [search] makes an older one still running return null. */
    suspend fun search(query: String): SearchResults?

    /** The "Try a search" suggestions, with this year in them. */
    suspend fun suggestions(year: Int): List<String>

    // ----- Watch state

    /** Save where the player is; saves nothing while the length is unknown (0). */
    suspend fun savePosition(key: PosKey, pos: Double, len: Double, now: Seconds)

    /** Where to start playing: 5 s before the saved place, or 0 when new or finished. */
    suspend fun startPosition(key: PosKey): Double

    /** The saved position, or null. */
    suspend fun progress(key: PosKey): Progress?

    /** The episode after this one, or null after the last. */
    suspend fun nextEpisode(key: PosKey): PosKey?

    /** Remove one title from Continue watching (forgets that position). */
    suspend fun removeFromContinue(key: PosKey)

    /** A live channel started playing in [version] (also after CH+/− or another quality):
     *  it heads Home's "Continue watching live TV", which keeps the newest 10. */
    suspend fun watchedChannel(id: Id, version: Int, now: Seconds)

    /** Removes a channel from Home's "Continue watching live TV". */
    suspend fun removeRecentChannel(id: Id)

    /** Every title watched, most recent first, each once. */
    suspend fun history(): List<HistoryEntry>

    /** Settings › Clear watch history. */
    suspend fun clearHistory()

    // ----- My list and favourite channels

    /** Add a movie or series to My list (on) or remove it; returns the new state. */
    suspend fun setInMyList(id: Id, on: Boolean, now: Seconds): Boolean
    suspend fun isInMyList(id: Id): Boolean

    /** Star a channel (on) or unstar it; returns the new state. */
    suspend fun setFavourite(id: Id, on: Boolean, now: Seconds): Boolean
    suspend fun isFavourite(id: Id): Boolean

    /** The favourite channels, in channel number order. */
    suspend fun favouriteChannels(): List<ChannelRow>

    // ----- Skip marks (per movie or series)

    suspend fun marks(id: Id): SkipMarks

    /** The intro runs from [start] to [end] (seconds from the beginning). */
    suspend fun setIntro(id: Id, start: Double, end: Double)

    /** The outro starts [fromEnd] seconds before the end. */
    suspend fun setOutro(id: Id, fromEnd: Double)
    suspend fun clearMarks(id: Id)

    /** Settings › Clear skip marks (every title). */
    suspend fun clearAllMarks()

    /** Which skip button to show while playing [key] at [pos] of [len] seconds (null: none). */
    suspend fun skipOffer(key: PosKey, pos: Double, len: Double): SkipOffer?

    // ----- Posters

    /** How to look for a poster for a title the provider sends none for (null: don't). */
    suspend fun posterLookup(id: Id): PosterLookup?

    /** Read one service's answer: the picture address to fetch, or null to try the next step. */
    suspend fun posterFromAnswer(id: Id, service: String, text: String): String?

    // ----- Missing years, countries, languages and genres, and IMDb ratings

    /** Give the brain what was looked up on this device (null: nothing yet), for all providers:
     *  once, before the first catalogue. Loading or building a catalogue fills it in. */
    suspend fun loadDetails(text: String?)

    /** What was looked up so far, to save (for [loadDetails]). */
    suspend fun detailsText(): String

    /** Whether something is to be looked up now: new titles, a new version's files, or the weekly
     *  ratings. [list]: the packed files.json. [slow]: a TV app that keeps no files. */
    suspend fun detailsDue(list: String, now: Seconds, slow: Boolean): Boolean

    /** What to read. Each file is given with [detailsOpen], [readPiece] until its end, and
     *  [detailsClose]. Throws "parse". */
    suspend fun detailsBegin(list: String, now: Seconds, slow: Boolean): DetailsPlan

    /** After the files: the next question to send, null when there is none (any more). */
    suspend fun detailsQuestion(): DetailsQuestion?

    /** The answer to it; null: the service could not be reached (asked again an hour later). */
    suspend fun detailsAnswer(answer: String?)
    suspend fun detailsOpen(name: String)

    /** The open file's next piece (small ones keep the brain free for other calls). */
    suspend fun readPiece(piece: ByteArray)

    /** Throws "parse" when the file was damaged or cut short: nothing of it is used. */
    suspend fun detailsClose()

    /** Every details file was read ("ratings" may be missing). True when something new is known:
     *  tiles have their IMDb badge from now on, the lists stay as they are until [detailsFill]. */
    suspend fun detailsEnd(now: Seconds): Boolean

    /** Forget what was being read. */
    suspend fun detailsStop()

    /** Put what is new into the open catalogue: filters, details pages, Home's rows. Every id
     *  stays the same title. */
    suspend fun detailsFill()

    /** Settings › About: the words after "Movie and series details" and after "IMDb ratings".
     *  [doing]: "", "reading" or "failed". */
    suspend fun detailsLines(doing: String): List<String>

    /** The IMDb badge of each title: its rating and its votes, both empty when it has none. */
    suspend fun badges(ids: List<Id>): List<List<String>>

    // ----- Live TV › Matches (docs/matches.md): beIN's schedule, Egypt time, team logos

    /** Give the brain the saved schedule (null: nothing yet). */
    suspend fun loadMatches(text: String?) {}

    /** What to download now: beIN's channel list (weekly), the schedule (3-hourly, or now when [force]). */
    suspend fun matchesDue(now: Seconds, days: Int, force: Boolean): MatchesDue = MatchesDue()

    /** A download's answer ([kind] "channels" or "schedule"); null text: it failed. */
    suspend fun matchesFromAnswer(kind: String, text: String?, now: Seconds): MatchesRead = MatchesRead()

    /** The cards for a competition filter ("All"), [days] ahead. */
    suspend fun matchesView(filter: String, now: Seconds, days: Int): MatchesView = MatchesView()

    /** The logo lookups still to make for a view's cards, at most [max]. */
    suspend fun logoSteps(filter: String, now: Seconds, days: Int, max: Int): List<LogoStep> = emptyList()

    /** A lookup's answer; null text: it failed (asked again later). Returns the logos found. */
    suspend fun logoFromAnswer(step: LogoStep, text: String?, now: Seconds): Int = 0

    // ----- The IPTViewer account (2026-12-19, not in the mockup; docs/account-sync.md)

    /** Tests only: a made-up account service at [base] (null: the real one). */
    suspend fun accountEndpoints(base: String?) {}

    /** What is wrong with a typed email and password before anything is sent (null: nothing). */
    suspend fun accountCheck(email: String, password: String): String? = null

    /** The request for sign in, create or the reset email ([AccountKind]). */
    suspend fun accountRequest(kind: String, email: String, password: String): HttpRequest = HttpRequest()

    /** Read that request's answer. */
    suspend fun accountAnswer(kind: String, status: Int, body: String): AccountAnswer = AccountAnswer(error = "")

    /** The saved account at start, or null (signed out of sync). */
    suspend fun accountSet(account: SyncAccount?) {}

    /** Something to sync changed since the last sync started. */
    suspend fun syncPending(): Boolean = false

    /** Starts a sync of the providers (never a password), the settings and the open provider's lists. */
    suspend fun syncStart(providers: List<SyncProvider>, open: String?): SyncNext = SyncNext(done = SyncDone())

    /** The answer to the last sync request ([open]: the provider open now). */
    suspend fun syncAnswer(status: Int, body: String, open: String?): SyncNext = SyncNext(done = SyncDone())

    // ----- Settings

    /** Every setting, Text size included ([SettingKeys]). */
    suspend fun settings(): List<Setting>

    /** Move a setting to its next choice; returns the new value. */
    suspend fun cycleSetting(key: String): String

    /** The settings file (IPTViewer-settings.json). [others]: the providers not open now. */
    suspend fun exportSettings(openName: String, others: List<ProviderLibrary>): String

    /** What importing a file would add, without changing anything. Throws "file". */
    suspend fun previewImport(text: String, openName: String, others: List<ProviderLibrary>): ImportPreview

    /** Merge a file; the open provider's library and the settings change here ([onSave] fires). */
    suspend fun mergeImport(text: String, openName: String, others: List<ProviderLibrary>): ImportResult

    // ----- Streams (addresses contain the login: never log them)

    /** A channel version: [version] indexes [ChannelRow.versions] (0 = best). */
    suspend fun liveUrl(id: Id, version: Int): String

    /** A movie copy: [copy] indexes [Detail.copies] (0 = first). */
    suspend fun movieUrl(id: Id, copy: Int): String

    /** An episode; needs [readEpisodes] for its series first. */
    suspend fun episodeUrl(key: PosKey): String

    // ----- Saving

    /** Give the brain what was saved for the open provider (null: nothing yet). */
    suspend fun loadLibrary(bytes: ByteArray?)

    /** Give the brain the saved shared settings (null: nothing yet). */
    suspend fun loadSettings(bytes: ByteArray?)

    /**
     * Called after every change to watch state, My list, favourites, marks or settings, with
     * the bytes to save. Called on the brain's thread: hand the bytes to storage and return.
     * The app wires this to storage once; the screens can ignore it.
     */
    fun onSave(listener: (SaveEvent) -> Unit)
}
