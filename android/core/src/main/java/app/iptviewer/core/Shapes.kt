// The shapes the brain answers with: the Kotlin side of samsung/contract/brain.d.ts, field
// for field (that file has the full comments). JSON names are the contract's.
package app.iptviewer.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonContentPolymorphicSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.jsonObject

/**
 * A title or channel: "m12" (movie), "s3" (series), "st40" (channel). Valid until the next
 * catalogue build or load.
 */
typealias Id = String

/** A watch position: "m12" for a movie, "s3:2:5" for season 2 episode 5 of series s3. */
typealias PosKey = String

/** Unix seconds. */
typealias Seconds = Long

/** The device's offset from UTC in seconds (7200 for UTC+2). See [localTzOffset]. */
typealias TzOffset = Long

/** The filters chosen on one list: facet name to value, at most one value per facet. */
typealias Filters = Map<String, String>

/** The eight filters, in this order everywhere, and the "Other" value. */
object Facets {
    const val LANGUAGE = "Language"
    const val COUNTRY = "Country"
    const val YEAR = "Year"
    const val GENRE = "Genre"
    const val QUALITY = "Quality"
    const val COLLECTION = "Collection"
    const val ACTOR = "Actor"
    const val AUDIO = "Audio"
    val ALL = listOf(LANGUAGE, COUNTRY, YEAR, GENRE, QUALITY, COLLECTION, ACTOR, AUDIO)

    /** Titles with no value for a filter. Shown as "Other" ([FacetValue.label]). */
    const val OTHER = "\u0001Other"
}

/** Which list a filter belongs to. */
object Lists {
    const val LIVE = "live"
    const val MOVIES = "movies"
    const val SERIES = "series"
}

/** The six lists, as the Xtream "action" names them, in the order the sync screen counts them. */
object ListActions {
    const val LIVE_CATEGORIES = "get_live_categories"
    const val LIVE_STREAMS = "get_live_streams"
    const val VOD_CATEGORIES = "get_vod_categories"
    const val VOD_STREAMS = "get_vod_streams"
    const val SERIES_CATEGORIES = "get_series_categories"
    const val SERIES = "get_series"
    val ALL = listOf(LIVE_CATEGORIES, LIVE_STREAMS, VOD_CATEGORIES, VOD_STREAMS, SERIES_CATEGORIES, SERIES)
}

/** A page of a long list. Lists cross to the screens in pages, never whole. */
@Serializable
data class Page<T>(val from: Int, val items: List<T>, val total: Int)

// ---------------------------------------------------------------------------- provider

/** The login, as typed on the Sign in screen. Never logged: [toString] leaves it out. */
@Serializable
data class Login(val server: String, val username: String, val password: String) {
    override fun toString(): String = "Login(…)"
}

/** One list address to fetch. Contains the login: never log it. */
@Serializable
data class ListRequest(val action: String, val url: String) {
    override fun toString(): String = "ListRequest($action)"
}

/** Addresses for the platform to fetch. They contain the login: never log them. */
@Serializable
data class ProviderRequests(val account: String, val lists: List<ListRequest>) {
    override fun toString(): String = "ProviderRequests(${lists.size} lists)"
}

@Serializable
enum class AccountState {
    @SerialName("active") ACTIVE,
    @SerialName("expired") EXPIRED,
    @SerialName("refused") REFUSED,
}

@Serializable
data class AccountCheck(
    val state: AccountState,
    /** when the account ends (null: no end date) */
    val expires: Seconds? = null,
    /** "Active until 14 June 2027", "Active, with no end date" */
    val accountLine: String = "",
    val expiredSentence: String = "",
    /** the Sign in screen's text when [state] is REFUSED ("" otherwise) */
    val refusedText: String = "",
)

/** What the Providers screen shows under a provider's name: the input of [Brain.providerLine]. */
sealed interface ProviderState {
    data object Checking : ProviderState
    data object SignedOut : ProviderState
    data object Unreachable : ProviderState
    data class Checked(val check: AccountCheck) : ProviderState
}

@Serializable
data class ProviderLine(
    val status: String,
    /** 0 neutral (checking), 1 fine, 2 a problem */
    val tone: Int,
)

// ---------------------------------------------------------------------------- catalogue

@Serializable
data class CatalogueSummary(
    val channels: Int,
    val movies: Int,
    val series: Int,
    /** when the lists were fetched (null: never) */
    val lastSynced: Seconds? = null,
    /** only from [Brain.buildCatalogue]: false when the lists hold just what the catalogue before held */
    val changed: Boolean = true,
)

// ---------------------------------------------------------------------------- tiles and rows

@Serializable
enum class TitleKind {
    @SerialName("movie") MOVIE,
    @SerialName("series") SERIES,
}

/** A movie or series poster tile. */
@Serializable
data class Tile(
    val id: Id,
    val kind: TitleKind,
    val title: String,
    /** under the name: "2026 · Action" */
    val caption: String,
    /** "#8A4B2A": the tile's colour while it has no picture */
    val colour: String,
    /** the provider's poster address, "" when none (then ask [Brain.posterLookup]) */
    val poster: String,
    val listed: Boolean,
    /** the IMDb badge: "8.8" and its votes "2.1M", "" when the title has no rating */
    val imdb: String = "",
    val votes: String = "",
)

/** A Continue watching tile. */
@Serializable
data class ContinueTile(
    val id: Id,
    val key: PosKey,
    val title: String,
    /** "S1 E4 · 26:34 left" or "1:02:03 left" */
    val sub: String,
    val colour: String,
    val poster: String,
    /** 0–100 */
    val pct: Double,
    val listed: Boolean,
    /** the IMDb badge, as on [Tile] */
    val imdb: String = "",
    val votes: String = "",
)

/** One banner movie on Home. */
@Serializable
data class BannerMovie(
    val id: Id,
    /** "Movie · Recently added" */
    val kicker: String,
    val title: String,
    /** "2026 · FHD · Arabic · Egypt · Comedy" */
    val meta: String,
    val colour: String,
    val poster: String,
    /** "In my list" or "Add to my list" */
    val listLabel: String,
    val listed: Boolean,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed interface HomeRow {
    val title: String

    @Serializable
    @SerialName("continue")
    data class Continue(override val title: String, val tiles: List<ContinueTile>) : HomeRow

    @Serializable
    @SerialName("posters")
    data class Posters(override val title: String, val tiles: List<Tile>) : HomeRow

    /** "Continue watching live TV" (not in the mockup): the channels watched last, newest first. */
    @Serializable
    @SerialName("live")
    data class Live(override val title: String, val tiles: List<RecentChannel>) : HomeRow
}

/** A "Continue watching live TV" tile: a channel, and the version it last played in. */
@Serializable
data class RecentChannel(
    val id: Id,
    val num: Int,
    val name: String,
    val colour: String,
    val logo: String,
    /** favourite: the heart is on */
    val fav: Boolean,
    /** the category, "Nile Sports" */
    val shelf: String,
    /** the caption after the LIVE badge: "7 · Nile Sports" */
    val sub: String,
    /** the version last picked; play with [Brain.liveUrl] */
    val version: Int = 0,
)

/** Home, already decided and ordered by the PC's rules (see brain.d.ts). */
@Serializable
data class Home(val banner: List<BannerMovie>, val rows: List<HomeRow>)

// ---------------------------------------------------------------------------- live TV

/** One entry of the Live TV category list. "Favourites" and "All" come first. */
@Serializable
data class LiveCategory(val name: String, val count: Int)

/** One playable version of a channel. */
@Serializable
data class ChannelVersion(
    /** "FHD", "H265 FHD", "LOW 2M", "Standard" … */
    val label: String,
    /** "4K", "FHD", "HD", "SD", "CAM" or "" */
    val quality: String,
)

/** One row of the channel list, also the preview and the player's channel list. */
@Serializable
data class ChannelRow(
    val id: Id,
    val num: Int,
    val name: String,
    val colour: String,
    /** the provider's logo address, "" when none */
    val logo: String,
    /** favourite: the star is on */
    val fav: Boolean,
    /** best first; play with [Brain.liveUrl] */
    val versions: List<ChannelVersion>,
    /** "FHD · HD · SD", or "10 versions" when more than 3 */
    val versionsLine: String,
)

// ---------------------------------------------------------------------------- filters

/** A filter worth offering on a list. */
@Serializable
data class FilterInfo(
    val facet: String,
    /** the chosen value ([Facets.OTHER] for Other), null for All */
    val value: String? = null,
    /** what the filter row shows beside the name: "All", "Arabic", "Other" */
    val shown: String,
)

/** One value of a filter, with how many titles the other chosen filters leave for it. */
@Serializable
data class FacetValue(val value: String, val label: String, val count: Int)

// ---------------------------------------------------------------------------- detail page

@Serializable
data class EpisodeRow(
    val key: PosKey,
    val num: Int,
    val title: String,
    /** "Watched", "12:34 left", the episode's length "42:10", or "" */
    val state: String,
    val pct: Double,
    /** the provider's picture for the episode, "" when none */
    val picture: String,
)

/** One provider copy of a movie, for the player's Quality button. */
@Serializable
data class CopyInfo(val label: String)

/** What the big button plays, and its words: "Play", "Resume from 12:34", "Play S1 E1". */
@Serializable
data class PlayTarget(val key: PosKey, val label: String)

@Serializable
data class Detail(
    val id: Id,
    val kind: TitleKind,
    val title: String,
    val kicker: String,
    val meta: String,
    val tagline: String,
    val colour: String,
    val poster: String,
    val play: PlayTarget,
    val listed: Boolean,
    val listLabel: String,
    /** "Provider category: …" */
    val fromCategories: String,
    /** "Listed as: …" */
    val fromListed: String,
    /** movies: the copies to choose from in the player */
    val copies: List<CopyInfo> = emptyList(),
    /** series: "Season 1" …; empty until [Brain.readEpisodes] has the series' answer */
    val seasons: List<String> = emptyList(),
    /** series: the season shown, from 1 (0 for a movie) */
    val season: Int = 0,
    val episodes: List<EpisodeRow> = emptyList(),
    /** movies: "More Comedy" and up to 4 such titles ("" and [] when none) */
    val moreTitle: String = "",
    val more: List<Tile> = emptyList(),
)

// ---------------------------------------------------------------------------- search

@Serializable
data class EpisodeHit(val key: PosKey, val series: String, val title: String)

@Serializable
data class SearchResults(
    val query: String,
    /** the words the query was read as: "Arabic", "Comedy", "Movies"; empty for a plain name */
    val tags: List<String>,
    val channels: List<ChannelRow>,
    val movies: List<Tile>,
    val series: List<Tile>,
    /** always empty for now (see brain.d.ts) */
    val episodes: List<EpisodeHit> = emptyList(),
)

// ---------------------------------------------------------------------------- watch state, marks

@Serializable
data class Progress(
    val pos: Double,
    val len: Double,
    /** 0–100 */
    val pct: Double,
    /** watched to 95% or more */
    val finished: Boolean,
)

@Serializable
data class HistoryEntry(val id: Id, val key: PosKey, val at: Seconds, val finished: Boolean)

@Serializable
data class Intro(val start: Double, val end: Double)

@Serializable
data class SkipMarks(
    /** intro start and end, seconds from the beginning */
    val intro: Intro? = null,
    /** outro length, seconds back from the end */
    val outro: Double? = null,
)

/** The skip button to show at a moment. */
@Serializable(with = SkipOfferSerializer::class)
sealed interface SkipOffer {
    val label: String

    /** "Skip intro": jump to [to]. */
    @Serializable
    data class Intro(override val label: String, val to: Double) : SkipOffer

    /** "Next episode", or "Skip credits" on the last episode or a movie ([next] null). */
    @Serializable
    data class Next(override val label: String, val next: PosKey? = null) : SkipOffer
}

internal object SkipOfferSerializer : JsonContentPolymorphicSerializer<SkipOffer>(SkipOffer::class) {
    override fun selectDeserializer(element: JsonElement): KSerializer<out SkipOffer> =
        if ("to" in element.jsonObject) SkipOffer.Intro.serializer() else SkipOffer.Next.serializer()
}

// ---------------------------------------------------------------------------- posters

/** One question to a poster service. The address holds only the title. */
@Serializable
data class PosterStep(
    /** "tvmaze", "wikipedia-ar" or "wikipedia-en" */
    val service: String,
    val url: String,
)

/** How to find a poster for a title the provider sends none for (see brain.d.ts). */
@Serializable
data class PosterLookup(val steps: List<PosterStep>, val pictureHosts: List<String>)

// ---------------------------------------------------------------------------- settings

/** The settings' keys. Text size is shared by every app (Small / Medium / Large). */
object SettingKeys {
    const val AUTOSKIP = "autoskip"
    const val AUDIO = "audio"
    const val SUBS = "subs"
    const val TEXT_SIZE = "textsize"

    /** Live TV › Matches on or off (On / Off) */
    const val MATCHES = "matches"
}

// ---------------------------------------------------------------------------- matches

/** What to download for Live TV › Matches now ([matchesDue]); each with [userAgent]. */
@Serializable
data class MatchesDue(val channels: String? = null, val schedule: String? = null, val userAgent: String = "")

/** How reading a download went. */
@Serializable
data class MatchesRead(val ok: Boolean = false, val count: Int = 0, val message: String = "")

/** A channel button on a match card: the provider's channel ("st4") and its name. */
@Serializable
data class MatchChannel(val id: Id = "", val name: String = "", val index: Int = 0)

/** One match card (docs/matches.md); times are Egypt time. */
@Serializable
data class MatchCard(
    val id: String = "",
    val home: String = "",
    val away: String = "",
    /** logo addresses, "" when none (the initials show) */
    @SerialName("home_logo") val homeLogo: String = "",
    @SerialName("away_logo") val awayLogo: String = "",
    @SerialName("home_initials") val homeInitials: String = "",
    @SerialName("away_initials") val awayInitials: String = "",
    val competition: String = "",
    /** "20:58" */
    val time: String = "",
    val live: Boolean = false,
    /** "since 20:58", "Not in your channels" or "" */
    val note: String = "",
    val channels: List<MatchChannel> = emptyList(),
    val start: Long = 0,
    val end: Long = 0,
)

/** Cards under a heading: "Live now", "Today", "Tomorrow · Sat 19 Dec" … */
@Serializable
data class MatchGroup(val title: String = "", val cards: List<MatchCard> = emptyList())

/** What Live TV › Matches shows. */
@Serializable
data class MatchesView(
    /** "ok", "loading", "failed" (nothing saved, the download failed) or "empty" */
    val state: String = "loading",
    val message: String = "",
    /** "Schedule from 16:10" when the saved list shows after a failed download */
    val stale: String = "",
    /** matches live now on the provider's channels */
    val live: Int = 0,
    /** "All", then each competition */
    val filters: List<String> = emptyList(),
    val filter: String = "All",
    val groups: List<MatchGroup> = emptyList(),
)

/** One logo lookup to make: ESPN's scoreboard of a league and day, or one team on TheSportsDB. */
@Serializable
data class LogoStep(val service: String = "", val key: String = "", val url: String = "")

@Serializable
data class Setting(
    val key: String,
    /** "Skip intro automatically", "Preferred audio", "Subtitles by default", "Text size" */
    val title: String,
    /** the current choice: "Off", "Arabic", "Medium" … */
    val value: String,
    /** every choice, in the order a press moves through them */
    val choices: List<String>,
)

/** One provider's saved watch state, as the platform keeps it. */
class ProviderLibrary(
    /** the provider's name, as on the Providers screen */
    val name: String,
    /** what [Brain.onSave] gave for it; null when it has none yet */
    val library: ByteArray?,
)

@Serializable
data class ImportPreview(
    /** one line per provider and one for the settings */
    val lines: List<String>,
    /** false when the file would change nothing */
    val changes: Boolean,
)

/** One provider's new library to save, by name. */
class NamedLibrary(val name: String, val library: ByteArray)

class ImportResult(
    val lines: List<String>,
    /** the shared settings to save */
    val settings: ByteArray,
    /** each provider's new library to save (only those that changed) */
    val libraries: List<NamedLibrary>,
)

// ---------------------------------------------------------------------------- saving

enum class SaveWhat { LIBRARY, SETTINGS, MATCHES }

/**
 * What to save after a change. LIBRARY is the open provider's watch state, My list,
 * favourite channels and skip marks; SETTINGS is shared by every provider.
 */
class SaveEvent(val what: SaveWhat, val bytes: ByteArray)
