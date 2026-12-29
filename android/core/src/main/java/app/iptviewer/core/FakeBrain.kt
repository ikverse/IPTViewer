package app.iptviewer.core

import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.delay

/**
 * A stand-in brain with made-up data shaped like the real answers, so screens can be built
 * and pictured without the real catalogue or the Rust library. Every title, channel and
 * address here is invented. It keeps watch positions, My list, favourites, marks and
 * settings in memory, and fires [onSave] like the real one.
 *
 * The rules are simplified (search is "the name contains the words", filters are exact
 * values); it is for building screens, not for checking rules: the real rules are tested on
 * [RustBrain].
 *
 * [latencyMs] makes every call wait that long, to see loading states. Call it from one
 * thread (the main thread), as screens do: unlike [RustBrain] it has no thread of its own.
 */
class FakeBrain(private val latencyMs: Long = 0) : Brain {

    // ------------------------------------------------------------------ the made-up catalogue

    private class FakeTitle(
        val id: Id,
        val kind: TitleKind,
        val title: String,
        val year: Int,
        val genre: String,
        val language: String,
        val country: String,
        val quality: String,
        val colour: String,
        val rating: Double,
        /** series: episodes per season */
        val seasons: List<Int> = emptyList(),
    )

    private class FakeChannel(val id: Id, val num: Int, val name: String, val category: String, val colour: String, val versions: List<ChannelVersion>)

    private val movies = listOf(
        FakeTitle("m0", TitleKind.MOVIE, "بيت الرمال", 2026, "Drama", "Arabic", "Egypt", "FHD", "#8A4B2A", 7.9),
        FakeTitle("m1", TitleKind.MOVIE, "The Lantern Keeper", 2026, "Adventure", "English", "United Kingdom", "4K", "#2A5B8A", 7.4),
        FakeTitle("m2", TitleKind.MOVIE, "ضحكة العيد", 2025, "Comedy", "Arabic", "Egypt", "HD", "#8A2A5B", 6.8),
        FakeTitle("m3", TitleKind.MOVIE, "Northbound Night", 2025, "Action", "English", "United States", "FHD", "#3C3C8A", 6.9),
        FakeTitle("m4", TitleKind.MOVIE, "رحلة إلى الجنوب", 2024, "Adventure", "Arabic", "Morocco", "FHD", "#2A8A6E", 7.1),
        FakeTitle("m5", TitleKind.MOVIE, "Paper Moons", 2024, "Comedy", "English", "Canada", "HD", "#8A7A2A", 6.5),
        FakeTitle("m6", TitleKind.MOVIE, "الحارس الأخير", 2023, "Action", "Arabic", "Saudi Arabia", "SD", "#5B2A8A", 6.2),
        FakeTitle("m7", TitleKind.MOVIE, "Glass Orchard", 2023, "Drama", "English", "United Kingdom", "FHD", "#2A7A8A", 8.1),
    )

    private val series = listOf(
        FakeTitle("s0", TitleKind.SERIES, "حكايات الحارة", 2026, "Drama", "Arabic", "Egypt", "FHD", "#7A3B1A", 8.0, listOf(30)),
        FakeTitle("s1", TitleKind.SERIES, "Harbour Lights", 2025, "Crime", "English", "United Kingdom", "FHD", "#1A3B7A", 7.7, listOf(8, 8, 6)),
        FakeTitle("s2", TitleKind.SERIES, "بيت العائلة", 2025, "Comedy", "Arabic", "Syria", "HD", "#7A1A5B", 7.2, listOf(15, 15)),
        FakeTitle("s3", TitleKind.SERIES, "The Quiet Valley", 2024, "Drama", "English", "Canada", "4K", "#1A7A5B", 7.9, listOf(10)),
        FakeTitle("s4", TitleKind.SERIES, "رمضان في القاهرة", 2026, "Drama", "Arabic", "Egypt", "FHD", "#5B1A7A", 7.5, listOf(30)),
    )

    private val channels = listOf(
        FakeChannel("st0", 1, "Nile Drama", "Arabic", "#8A4B2A", listOf(ChannelVersion("FHD", "FHD"), ChannelVersion("HD", "HD"), ChannelVersion("SD", "SD"))),
        FakeChannel("st1", 2, "قناة الأفلام", "Arabic", "#2A5B8A", listOf(ChannelVersion("H265 FHD", "FHD"), ChannelVersion("HD", "HD"))),
        FakeChannel("st2", 3, "Gulf Sports 1", "Sports", "#2A8A6E", listOf(ChannelVersion("4K", "4K"), ChannelVersion("FHD", "FHD"), ChannelVersion("HD", "HD"), ChannelVersion("LOW 2M", "SD"))),
        FakeChannel("st3", 4, "Gulf Sports 2", "Sports", "#3C3C8A", listOf(ChannelVersion("FHD", "FHD"))),
        FakeChannel("st4", 5, "أخبار اليوم", "News", "#8A2A5B", listOf(ChannelVersion("HD", "HD"), ChannelVersion("SD", "SD"))),
        FakeChannel("st5", 6, "World News 24", "News", "#5B2A8A", listOf(ChannelVersion("Standard", ""))),
        FakeChannel("st6", 7, "Kids Planet", "Kids", "#8A7A2A", listOf(ChannelVersion("HD", "HD"))),
        FakeChannel("st7", 8, "سينما العائلة", "Arabic", "#2A7A8A", listOf(ChannelVersion("FHD", "FHD"), ChannelVersion("SD", "SD"))),
    )

    // ------------------------------------------------------------------ what it keeps

    private class Pos(val pos: Double, val len: Double, val at: Seconds)

    private val listeners = CopyOnWriteArrayList<(SaveEvent) -> Unit>()
    private var login: Login? = null
    private var listsRead = 0
    private var syncedAt: Seconds? = 1_797_109_440
    private val positions = LinkedHashMap<PosKey, Pos>()
    private val myList = LinkedHashMap<Id, Seconds>()
    private val favourites = LinkedHashMap<Id, Seconds>()
    /** recently watched channels, newest first: (id, version) */
    private val recent = mutableListOf<Pair<Id, Int>>()
    private val marks = HashMap<Id, SkipMarks>()
    private val settings = linkedMapOf(
        SettingKeys.AUTOSKIP to "Off",
        SettingKeys.AUDIO to "Arabic",
        SettingKeys.SUBS to "Off",
        SettingKeys.TEXT_SIZE to "Medium",
        SettingKeys.MATCHES to "On",
    )
    private val choices = mapOf(
        SettingKeys.AUTOSKIP to listOf("Off", "On"),
        SettingKeys.AUDIO to listOf("Arabic", "English", "Original"),
        SettingKeys.SUBS to listOf("Off", "Arabic", "English"),
        SettingKeys.TEXT_SIZE to listOf("Small", "Medium", "Large"),
        SettingKeys.MATCHES to listOf("On", "Off"),
    )
    private val settingTitles = mapOf(
        SettingKeys.AUTOSKIP to "Skip intro automatically",
        SettingKeys.AUDIO to "Preferred audio",
        SettingKeys.SUBS to "Subtitles by default",
        SettingKeys.TEXT_SIZE to "Text size",
        SettingKeys.MATCHES to "Matches",
    )
    private var searchCount = 0L

    private suspend fun wait() {
        if (latencyMs > 0) delay(latencyMs)
    }

    private fun saved(what: SaveWhat) {
        val text = when (what) {
            SaveWhat.LIBRARY -> "{\"fake\":\"library\",\"positions\":${positions.size},\"myList\":${myList.size},\"favourites\":${favourites.size}}"
            SaveWhat.SETTINGS -> settings.entries.joinToString(",", "{", "}") { "\"${it.key}\":\"${it.value}\"" }
            SaveWhat.MATCHES -> "{}"
        }
        val e = SaveEvent(what, text.encodeToByteArray())
        for (l in listeners) l(e)
    }

    private fun title(id: Id): FakeTitle =
        (movies + series).firstOrNull { it.id == id } ?: throw BrainException("invalid", "There is no title $id.")

    private fun chan(id: Id): FakeChannel = channels.firstOrNull { it.id == id } ?: throw BrainException("invalid", "There is no channel $id.")

    private fun tile(t: FakeTitle) = Tile(t.id, t.kind, t.title, "${t.year} · ${t.genre}", t.colour, "", t.id in myList, imdb(t), votes(t))

    /** A made-up IMDb rating on most titles. */
    private fun imdb(t: FakeTitle) = if (t.title.length % 5 == 0) "" else "${5 + t.title.length % 4}.${t.title.length * 7 % 10}"
    private fun votes(t: FakeTitle) = if (t.title.length % 5 == 0) "" else listOf("950", "12K", "184K", "2.1M")[t.title.length % 4]

    private fun row(c: FakeChannel) = ChannelRow(
        c.id, c.num, c.name, c.colour, "", c.id in favourites, c.versions,
        if (c.versions.size > 3) "${c.versions.size} versions" else c.versions.joinToString(" · ") { it.label },
    )

    private fun listLabel(on: Boolean) = if (on) "In my list" else "Add to my list"

    private fun clock(s: Double): String {
        val t = s.toLong()
        val h = t / 3600
        val m = (t % 3600) / 60
        val sec = t % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, sec) else "%d:%02d".format(m, sec)
    }

    /** "s1:2:5" → (s1, 2, 5); "m3" → (m3, null, null). */
    private fun parts(key: PosKey): Triple<Id, Int?, Int?> {
        val p = key.split(":")
        return Triple(p[0], p.getOrNull(1)?.toIntOrNull(), p.getOrNull(2)?.toIntOrNull())
    }

    private fun facetOf(t: FakeTitle, facet: String): String? = when (facet) {
        Facets.LANGUAGE -> t.language
        Facets.COUNTRY -> t.country
        Facets.YEAR -> t.year.toString()
        Facets.GENRE -> t.genre
        Facets.QUALITY -> t.quality
        else -> null
    }

    private fun channelFacet(c: FakeChannel, facet: String): String? = when (facet) {
        Facets.QUALITY -> c.versions.first().quality.ifEmpty { null }
        Facets.LANGUAGE -> if (c.name.any { it in '\u0600'..'\u06FF' }) "Arabic" else "English"
        else -> null
    }

    private fun pool(list: String) = when (list) {
        Lists.MOVIES -> movies
        Lists.SERIES -> series
        else -> throw BrainException("invalid", "There is no list $list.")
    }

    private fun matches(t: FakeTitle, chosen: Filters) =
        chosen.all { (f, v) -> (facetOf(t, f) ?: Facets.OTHER) == v }

    private fun channelMatches(c: FakeChannel, chosen: Filters) =
        chosen.all { (f, v) -> (channelFacet(c, f) ?: Facets.OTHER) == v }

    private fun channelsIn(category: String, filters: Filters): List<FakeChannel> = channels.filter {
        channelMatches(it, filters) && when (category) {
            "All" -> true
            "Favourites" -> it.id in favourites
            else -> it.category == category
        }
    }

    // ------------------------------------------------------------------ provider

    override suspend fun setLogin(login: Login) { wait(); this.login = login }
    override suspend fun clearLogin() { wait(); login = null }

    override suspend fun requests(): ProviderRequests {
        wait()
        val l = login ?: throw BrainException("no-login", "Sign in first.")
        val base = "${l.server.trimEnd('/')}/player_api.php?username=${l.username}&password=${l.password}"
        return ProviderRequests(base, ListActions.ALL.map { ListRequest(it, "$base&action=$it") })
    }

    override suspend fun readAccount(text: String, tz: TzOffset): AccountCheck {
        wait()
        if (!text.trimStart().startsWith("{")) throw BrainException("parse", "This is not an IPTV provider's answer.")
        if ("\"auth\":0" in text.replace(" ", "")) {
            return AccountCheck(AccountState.REFUSED, null, "", "", "The provider did not accept this username and password.")
        }
        return AccountCheck(AccountState.ACTIVE, 1_893_456_000, "Active until 1 January 2030", "", "")
    }

    override suspend fun providerLine(state: ProviderState, tz: TzOffset): ProviderLine {
        wait()
        return when (state) {
            ProviderState.Checking -> ProviderLine("Checking…", 0)
            ProviderState.SignedOut -> ProviderLine("Signed out", 2)
            ProviderState.Unreachable -> ProviderLine("Can't be reached", 2)
            is ProviderState.Checked -> when (state.check.state) {
                AccountState.ACTIVE -> ProviderLine(state.check.accountLine, 1)
                AccountState.EXPIRED -> ProviderLine("Expired", 2)
                AccountState.REFUSED -> ProviderLine("Login not accepted", 2)
            }
        }
    }

    override suspend fun hostOf(server: String): String {
        wait()
        return server.substringAfter("://").substringBefore('/').substringBefore(':')
    }

    override suspend fun mask(text: String): String {
        wait()
        val l = login ?: return text
        return text.replace(l.password, "***").replace(l.username, "***")
    }

    // ------------------------------------------------------------------ labels

    override suspend fun clockLabel(now: Seconds, tz: TzOffset): String {
        wait()
        return "Sat 12 Dec · 21:04"
    }

    override suspend fun syncedLabel(then: Seconds, now: Seconds, tz: TzOffset): String {
        wait()
        return if (now - then < 86_400) "Today 20:58" else "12 December 20:58"
    }

    // ------------------------------------------------------------------ catalogue

    override suspend fun readList(action: String, text: String): Int {
        wait()
        if (action !in ListActions.ALL) throw BrainException("invalid", "There is no list $action.")
        listsRead++
        return when (action) {
            ListActions.LIVE_STREAMS -> channels.size
            ListActions.VOD_STREAMS -> movies.size
            ListActions.SERIES -> series.size
            else -> 4
        }
    }

    override suspend fun buildCatalogue(now: Seconds): CatalogueSummary {
        wait()
        listsRead = 0
        syncedAt = now
        return CatalogueSummary(channels.size, movies.size, series.size, now)
    }

    override suspend fun saveCatalogue(): ByteArray {
        wait()
        return "{\"fake\":\"catalogue\",\"synced\":$syncedAt}".encodeToByteArray()
    }

    override suspend fun loadCatalogue(bytes: ByteArray): CatalogueSummary? {
        wait()
        if (!bytes.decodeToString().contains("\"fake\":\"catalogue\"")) return null
        return CatalogueSummary(channels.size, movies.size, series.size, syncedAt)
    }

    override suspend fun summary(): CatalogueSummary? {
        wait()
        return CatalogueSummary(channels.size, movies.size, series.size, syncedAt)
    }

    // ------------------------------------------------------------------ browsing

    private fun continueTiles(): List<ContinueTile> = positions.entries.reversed().mapNotNull { (key, p) ->
        val (id, s, e) = parts(key)
        val t = (movies + series).firstOrNull { it.id == id } ?: return@mapNotNull null
        if (p.pos >= p.len * 0.95) return@mapNotNull null
        val left = "${clock(p.len - p.pos)} left"
        ContinueTile(id, key, t.title, if (s != null) "S$s E$e · $left" else left, t.colour, "", p.pos * 100 / p.len, id in myList, imdb(t), votes(t))
    }

    override suspend fun home(day: Long): Home {
        val year = 1970 + (day / 365.2425).toInt()
        wait()
        val banner = movies.take(3).map {
            BannerMovie(it.id, "Movie · Recently added", it.title, "${it.year} · ${it.quality} · ${it.language} · ${it.country} · ${it.genre}", it.colour, "", listLabel(it.id in myList), it.id in myList)
        }
        val rows = mutableListOf<HomeRow>()
        continueTiles().takeIf { it.isNotEmpty() }?.let { rows += HomeRow.Continue("Continue watching", it) }
        recent.mapNotNull { (id, v) -> channels.firstOrNull { it.id == id }?.let { c ->
            RecentChannel(c.id, c.num, c.name, c.colour, "", c.id in favourites, c.category, "${c.num} · ${c.category}", v)
        } }.takeIf { it.isNotEmpty() }?.let { rows += HomeRow.Live("Continue watching live TV", it) }
        fun posters(title: String, ts: List<FakeTitle>) {
            if (ts.isNotEmpty()) rows += HomeRow.Posters(title, ts.map(::tile))
        }
        posters("Recently added Arabic movies", movies.drop(1).filter { it.language == "Arabic" })
        posters("Recently added English movies", movies.drop(1).filter { it.language == "English" })
        posters("Recently added Arabic series", series.filter { it.language == "Arabic" })
        posters("Recently added English series", series.filter { it.language == "English" })
        posters("My list", myList.keys.reversed().mapNotNull { id -> (movies + series).firstOrNull { it.id == id } })
        posters("Ramadan $year", series.filter { it.title.contains("رمضان") })
        posters("Top rated", (movies + series).sortedByDescending { it.rating }.take(6))
        return Home(banner, rows)
    }

    override suspend fun liveCategories(filters: Filters): List<LiveCategory> {
        wait()
        val names = listOf("Favourites", "All") + channels.map { it.category }.distinct()
        return names.map { LiveCategory(it, channelsIn(it, filters).size) }
    }

    override suspend fun channels(category: String, filters: Filters, from: Int, count: Int): Page<ChannelRow> {
        wait()
        val all = channelsIn(category, filters)
        return Page(from, all.drop(from).take(count).map(::row), all.size)
    }

    override suspend fun channel(id: Id): ChannelRow {
        wait()
        return row(chan(id))
    }

    private fun valuesOf(list: String, facet: String, chosen: Filters): List<FacetValue> {
        val rest = chosen - facet
        val vals: List<String> = if (list == Lists.LIVE) {
            channels.filter { channelMatches(it, rest) }.map { channelFacet(it, facet) ?: Facets.OTHER }
        } else {
            pool(list).filter { matches(it, rest) }.map { facetOf(it, facet) ?: Facets.OTHER }
        }
        val counted = vals.groupingBy { it }.eachCount()
        val ordered = when (facet) {
            Facets.YEAR -> counted.entries.sortedByDescending { it.key }
            Facets.QUALITY -> counted.entries.sortedBy { listOf("4K", "FHD", "HD", "SD", "CAM").indexOf(it.key).let { i -> if (i < 0) 99 else i } }
            else -> counted.entries.sortedByDescending { it.value }
        }.sortedBy { it.key == Facets.OTHER }
        return ordered.map { FacetValue(it.key, if (it.key == Facets.OTHER) "Other" else it.key, it.value) }
    }

    override suspend fun filters(list: String, chosen: Filters): List<FilterInfo> {
        wait()
        return Facets.ALL.filter { valuesOf(list, it, emptyMap()).size >= 2 }.map { f ->
            val v = chosen[f]
            FilterInfo(f, v, when (v) { null -> "All"; Facets.OTHER -> "Other"; else -> v })
        }
    }

    override suspend fun filterValues(list: String, facet: String, chosen: Filters): List<FacetValue> {
        wait()
        return valuesOf(list, facet, chosen)
    }

    override suspend fun titles(list: String, chosen: Filters, from: Int, count: Int): Page<Tile> {
        wait()
        val all = pool(list).filter { matches(it, chosen) }
        return Page(from, all.drop(from).take(count).map(::tile), all.size)
    }

    private fun episodeName(t: FakeTitle, n: Int): String =
        if (t.language == "Arabic") "الحلقة $n" else listOf("The Arrival", "Low Tide", "Old Friends", "The Long Road", "Night Shift", "Home Again", "The Letter", "Last Light")[(n - 1) % 8]

    override suspend fun detail(id: Id, season: Int?): Detail {
        wait()
        val t = title(id)
        val on = id in myList
        val base = Detail(
            id = id, kind = t.kind, title = t.title,
            kicker = if (t.kind == TitleKind.MOVIE) "Movie · ${t.genre}" else "Series · ${t.genre}",
            meta = "${t.year} · ${t.quality}",
            tagline = "${t.language} · ${t.country} · ${t.genre}",
            colour = t.colour, poster = "",
            play = PlayTarget(id, "Play"), listed = on, listLabel = listLabel(on),
            fromCategories = "Provider category: ${t.language} ${if (t.kind == TitleKind.MOVIE) "Movies" else "Series"}",
            fromListed = "Listed as: ${t.title} (${t.year})",
        )
        if (t.kind == TitleKind.MOVIE) {
            val p = positions[id]
            val label = if (p != null && p.pos < p.len * 0.95) "Resume from ${clock((p.pos - 5).coerceAtLeast(0.0))}" else "Play"
            val more = movies.filter { it.genre == t.genre && it.id != id }.take(4)
            return base.copy(
                play = PlayTarget(id, label),
                copies = listOf(CopyInfo(t.quality), CopyInfo("Copy 2")),
                moreTitle = if (more.isEmpty()) "" else "More ${t.genre}",
                more = more.map(::tile),
            )
        }
        // the season holding the episode to resume, else the one asked for, else the first
        val last = positions.keys.lastOrNull { it.startsWith("$id:") }?.let { parts(it) }
        val s = (season ?: last?.second ?: 1).coerceIn(1, t.seasons.size)
        val eps = (1..t.seasons[s - 1]).map { n ->
            val key = "$id:$s:$n"
            val p = positions[key]
            val state = when {
                p == null -> "42:10"
                p.pos >= p.len * 0.95 -> "Watched"
                else -> "${clock(p.len - p.pos)} left"
            }
            EpisodeRow(key, n, episodeName(t, n), state, p?.let { it.pos * 100 / it.len } ?: 0.0, "")
        }
        val play = if (last != null) {
            val key = "$id:${last.second}:${last.third}"
            PlayTarget(key, "Resume S${last.second} E${last.third} from ${clock(positions[key]!!.pos)}")
        } else {
            PlayTarget("$id:1:1", "Play S1 E1")
        }
        return base.copy(play = play, seasons = t.seasons.indices.map { "Season ${it + 1}" }, season = s, episodes = eps)
    }

    override suspend fun episodesRequest(id: Id): String {
        wait()
        val l = login ?: throw BrainException("no-login", "Sign in first.")
        return "${l.server.trimEnd('/')}/player_api.php?username=${l.username}&password=${l.password}&action=get_series_info&series_id=${id.drop(1)}"
    }

    override suspend fun readEpisodes(id: Id, text: String) {
        wait()
        title(id)
    }

    override suspend fun myList(): List<Tile> {
        wait()
        return myList.keys.reversed().map { tile(title(it)) }
    }

    // ------------------------------------------------------------------ search

    override suspend fun search(query: String): SearchResults? {
        val mine = ++searchCount
        wait()
        if (mine != searchCount) return null
        val words = query.lowercase().split(' ').filter { it.isNotBlank() }
        val tags = mutableListOf<String>()
        val names = mutableListOf<String>()
        for (w in words) {
            when (w) {
                "arabic", "عربي" -> tags += "Arabic"
                "english", "انجليزي" -> tags += "English"
                "comedy", "كوميدي" -> tags += "Comedy"
                "drama", "دراما" -> tags += "Drama"
                "movies", "افلام" -> tags += "Movies"
                "series", "مسلسلات" -> tags += "Series"
                else -> names += w
            }
        }
        fun fits(t: FakeTitle) = names.all { t.title.lowercase().contains(it) } &&
            tags.all { it == "Movies" || it == "Series" || it == t.language || it == t.genre }
        val wantMovies = "Series" !in tags
        val wantSeries = "Movies" !in tags
        return SearchResults(
            query = query,
            tags = tags,
            channels = if (tags.isEmpty()) channels.filter { c -> names.all { c.name.lowercase().contains(it) } }.map(::row) else emptyList(),
            movies = if (wantMovies) movies.filter(::fits).map(::tile) else emptyList(),
            series = if (wantSeries) series.filter(::fits).map(::tile) else emptyList(),
        )
    }

    override suspend fun suggestions(year: Int): List<String> {
        wait()
        return listOf("arabic comedy", "ramadan $year egypt", "english movies", "drama series")
    }

    // ------------------------------------------------------------------ watch state

    override suspend fun savePosition(key: PosKey, pos: Double, len: Double, now: Seconds) {
        wait()
        if (len <= 0) return
        positions.remove(key)
        positions[key] = Pos(pos, len, now)
        saved(SaveWhat.LIBRARY)
    }

    override suspend fun startPosition(key: PosKey): Double {
        wait()
        val p = positions[key] ?: return 0.0
        return if (p.pos >= p.len * 0.95) 0.0 else (p.pos - 5).coerceAtLeast(0.0)
    }

    override suspend fun progress(key: PosKey): Progress? {
        wait()
        val p = positions[key] ?: return null
        return Progress(p.pos, p.len, p.pos * 100 / p.len, p.pos >= p.len * 0.95)
    }

    override suspend fun nextEpisode(key: PosKey): PosKey? {
        wait()
        val (id, s, e) = parts(key)
        if (s == null || e == null) return null
        val t = title(id)
        return when {
            e < t.seasons[s - 1] -> "$id:$s:${e + 1}"
            s < t.seasons.size -> "$id:${s + 1}:1"
            else -> null
        }
    }

    override suspend fun removeFromContinue(key: PosKey) {
        wait()
        if (positions.remove(key) != null) saved(SaveWhat.LIBRARY)
    }

    override suspend fun history(): List<HistoryEntry> {
        wait()
        val seen = LinkedHashMap<Id, HistoryEntry>()
        for ((key, p) in positions.entries.sortedByDescending { it.value.at }) {
            val id = parts(key).first
            if (id !in seen) seen[id] = HistoryEntry(id, key, p.at, p.pos >= p.len * 0.95)
        }
        return seen.values.toList()
    }

    override suspend fun watchedChannel(id: Id, version: Int, now: Seconds) {
        wait()
        chan(id)
        recent.removeAll { it.first == id }
        recent.add(0, id to version)
        while (recent.size > 10) recent.removeAt(recent.size - 1)
        saved(SaveWhat.LIBRARY)
    }

    override suspend fun removeRecentChannel(id: Id) {
        wait()
        if (recent.removeAll { it.first == id }) saved(SaveWhat.LIBRARY)
    }

    override suspend fun clearHistory() {
        wait()
        positions.clear()
        recent.clear()
        saved(SaveWhat.LIBRARY)
    }

    // ------------------------------------------------------------------ My list, favourites

    override suspend fun setInMyList(id: Id, on: Boolean, now: Seconds): Boolean {
        wait()
        title(id)
        if (on) myList[id] = now else myList.remove(id)
        saved(SaveWhat.LIBRARY)
        return on
    }

    override suspend fun isInMyList(id: Id): Boolean { wait(); return id in myList }

    override suspend fun setFavourite(id: Id, on: Boolean, now: Seconds): Boolean {
        wait()
        chan(id)
        if (on) favourites[id] = now else favourites.remove(id)
        saved(SaveWhat.LIBRARY)
        return on
    }

    override suspend fun isFavourite(id: Id): Boolean { wait(); return id in favourites }

    override suspend fun favouriteChannels(): List<ChannelRow> {
        wait()
        return channels.filter { it.id in favourites }.map(::row)
    }

    // ------------------------------------------------------------------ skip marks

    override suspend fun marks(id: Id): SkipMarks { wait(); return marks[id] ?: SkipMarks() }

    override suspend fun setIntro(id: Id, start: Double, end: Double) {
        wait()
        if (end <= start) throw BrainException("invalid", "The intro must end after it starts.")
        marks[id] = (marks[id] ?: SkipMarks()).copy(intro = Intro(start, end))
        saved(SaveWhat.LIBRARY)
    }

    override suspend fun setOutro(id: Id, fromEnd: Double) {
        wait()
        marks[id] = (marks[id] ?: SkipMarks()).copy(outro = fromEnd)
        saved(SaveWhat.LIBRARY)
    }

    override suspend fun clearMarks(id: Id) { wait(); marks.remove(id); saved(SaveWhat.LIBRARY) }
    override suspend fun clearAllMarks() { wait(); marks.clear(); saved(SaveWhat.LIBRARY) }

    override suspend fun skipOffer(key: PosKey, pos: Double, len: Double): SkipOffer? {
        wait()
        val id = parts(key).first
        val m = marks[id] ?: return null
        m.intro?.let { if (pos >= it.start && pos < it.end) return SkipOffer.Intro("Skip intro", it.end) }
        m.outro?.let {
            if (len > 0 && pos >= len - it) {
                val next = nextEpisode(key)
                return SkipOffer.Next(if (next != null) "Next episode" else "Skip credits", next)
            }
        }
        return null
    }

    // ------------------------------------------------------------------ posters

    override suspend fun posterLookup(id: Id): PosterLookup? { wait(); return null }

    /** Live TV › Matches: a fixed schedule on the sports channels (pictures and screen tests). */
    override suspend fun matchesView(filter: String, now: Seconds, days: Int): MatchesView {
        wait()
        fun ch(id: Id) = channels.first { it.id == id }.let { MatchChannel(it.id, it.name) }
        fun ini(t: String) = t.split(' ').filter { it.length > 2 }.let { w -> if (w.size == 1) w[0].take(2).uppercase() else w.take(2).map { it[0] }.joinToString("") }
        fun card(home: String, away: String, comp: String, time: String, live: Boolean, chans: List<Id>): MatchCard {
            val cs = chans.map(::ch)
            val note = if (cs.isEmpty()) "Not in your channels" else if (live) "since $time" else ""
            return MatchCard("m_${home}_$away".replace(' ', '-'), home, away, "", "", ini(home), ini(away), comp, time, live, note, cs)
        }
        val groups = listOf(
            MatchGroup("Live now", listOf(card("Arsenal", "Manchester United", "Premier League", "20:28", true, listOf("st2", "st3")), card("Al Ahly", "Esperance de Tunis", "CAF Champions League", "20:58", true, listOf("st2")))),
            MatchGroup("Today", listOf(card("Real Madrid", "Sevilla", "LaLiga", "21:43", false, listOf("st3")), card("Inter", "Napoli", "Serie A", "21:28", false, listOf("st2")))),
            MatchGroup("Tomorrow · Sun 13 Dec", listOf(card("Liverpool", "Chelsea", "Premier League", "17:58", false, listOf("st2")), card("Zamalek", "Simba", "CAF Confederation Cup", "18:58", false, listOf("st3")), card("Barcelona", "Valencia", "LaLiga", "22:43", false, emptyList()))),
        )
        val filters = listOf("All") + groups.flatMap { g -> g.cards.map { it.competition } }.distinct()
        val f = if (filter in filters) filter else "All"
        val shown = groups.map { g -> g.copy(cards = g.cards.filter { f == "All" || it.competition == f }) }.filter { it.cards.isNotEmpty() }
        return MatchesView("ok", "", "", 2, filters, f, shown)
    }
    override suspend fun posterFromAnswer(id: Id, service: String, text: String): String? { wait(); return null }

    // ------------------------------------------------------------------ details: nothing is looked up

    override suspend fun loadDetails(text: String?) = Unit
    override suspend fun detailsText(): String = ""
    override suspend fun detailsDue(list: String, now: Seconds, slow: Boolean): Boolean = false
    override suspend fun detailsBegin(list: String, now: Seconds, slow: Boolean): DetailsPlan = DetailsPlan(emptyList())
    override suspend fun detailsQuestion(): DetailsQuestion? = null
    override suspend fun detailsAnswer(answer: String?) = Unit
    override suspend fun detailsOpen(name: String) = Unit
    override suspend fun readPiece(piece: ByteArray) = Unit
    override suspend fun detailsClose() = Unit
    override suspend fun detailsEnd(now: Seconds): Boolean = false
    override suspend fun detailsStop() = Unit
    override suspend fun detailsFill() = Unit
    override suspend fun detailsLines(doing: String): List<String> = emptyList()
    override suspend fun movedIds(ids: List<Id>): List<Id?> = ids

    override suspend fun badges(ids: List<Id>): List<List<String>> = ids.map { listOf("", "") }

    // ------------------------------------------------------------------ settings

    override suspend fun settings(): List<Setting> {
        wait()
        return settings.map { (k, v) -> Setting(k, settingTitles.getValue(k), v, choices.getValue(k)) }
    }

    override suspend fun cycleSetting(key: String): String {
        wait()
        val c = choices[key] ?: throw BrainException("invalid", "There is no setting $key.")
        val next = c[(c.indexOf(settings[key]) + 1) % c.size]
        settings[key] = next
        saved(SaveWhat.SETTINGS)
        return next
    }

    override suspend fun exportSettings(openName: String, others: List<ProviderLibrary>): String {
        wait()
        return "{\"format\":\"IPTViewer settings\",\"fake\":true,\"providers\":[\"$openName\"${others.joinToString("") { ",\"${it.name}\"" }}]}"
    }

    override suspend fun previewImport(text: String, openName: String, others: List<ProviderLibrary>): ImportPreview {
        wait()
        if (!text.contains("IPTViewer settings")) throw BrainException("file", "This is not an IPTViewer settings file.")
        return ImportPreview(listOf("$openName: nothing new"), false)
    }

    override suspend fun mergeImport(text: String, openName: String, others: List<ProviderLibrary>): ImportResult {
        val p = previewImport(text, openName, others)
        return ImportResult(p.lines, settings.toString().encodeToByteArray(), emptyList())
    }

    // ------------------------------------------------------------------ streams (made-up addresses)

    override suspend fun liveUrl(id: Id, version: Int): String { wait(); chan(id); return "http://fake.invalid/live/$id/$version.ts" }
    override suspend fun movieUrl(id: Id, copy: Int): String { wait(); title(id); return "http://fake.invalid/movie/$id/$copy.mp4" }
    override suspend fun episodeUrl(key: PosKey): String { wait(); return "http://fake.invalid/series/${key.replace(':', '-')}.mkv" }

    // ------------------------------------------------------------------ saving

    override suspend fun loadLibrary(bytes: ByteArray?) { wait() }
    override suspend fun loadSettings(bytes: ByteArray?) { wait() }

    override fun onSave(listener: (SaveEvent) -> Unit) {
        listeners += listener
    }
}
