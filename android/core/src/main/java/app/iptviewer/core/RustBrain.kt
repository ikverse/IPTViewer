package app.iptviewer.core

import java.io.Closeable
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.yield
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

/**
 * The real brain: the shared Rust core (`core-brain/`) over JNI. The Android side of
 * `samsung/core-wasm/worker.ts` and `client.ts`:
 * - every call runs on one background thread of its own, one at a time;
 * - a newer [search] makes an older one still waiting or running return null;
 * - the `saves` of each answer go to the [onSave] listeners;
 * - `now` is added to [readAccount] and [providerLine], as the worker does;
 * - once a catalogue is ready, the search index is made when the brain has been quiet for
 *   1.5 seconds, so Home does not wait for it.
 *
 * Make one with [RustBrain.create]; [close] frees it.
 */
class RustBrain private constructor(private val handle: Long) : Brain, Closeable {

    companion object {
        /** Loads the brain library (once) and starts a brain. */
        fun create(): RustBrain {
            NativeBrain.load()
            return RustBrain(NativeBrain.create())
        }

        private const val WARM_AFTER_MS = 1500L

        internal val json = Json {
            ignoreUnknownKeys = true
            coerceInputValues = true
        }
    }

    private val executor = Executors.newSingleThreadExecutor { r -> Thread(r, "iptviewer-brain").apply { isDaemon = true } }
    private val dispatcher = executor.asCoroutineDispatcher()
    private val scope = CoroutineScope(SupervisorJob() + dispatcher)
    private val listeners = CopyOnWriteArrayList<(SaveEvent) -> Unit>()
    private val newestSearch = AtomicLong()

    // only touched on the brain's thread
    private var closed = false
    private var warmWanted = false
    private var warm: Job? = null

    // ------------------------------------------------------------------ plumbing

    /** Runs [work] on the brain's thread and unpacks its answer: the `ok` value. */
    private suspend fun answer(work: () -> ByteArray?): JsonElement = withContext(dispatcher) {
        if (closed) throw BrainException("invalid", "The brain was closed.")
        val bytes = work()
        warmLater()
        if (bytes == null) throw BrainException("invalid", "The brain stopped on this call.")
        unpack(json.parseToJsonElement(bytes.decodeToString()).jsonObject)
    }

    private fun unpack(r: JsonObject): JsonElement {
        (r["saves"] as? JsonObject)?.let { s ->
            s["library"]?.let { save(SaveWhat.LIBRARY, it.jsonPrimitive.content) }
            s["settings"]?.let { save(SaveWhat.SETTINGS, it.jsonPrimitive.content) }
            s["matches"]?.let { save(SaveWhat.MATCHES, it.jsonPrimitive.content) }
        }
        (r["err"] as? JsonObject)?.let { e ->
            throw BrainException(e["kind"]?.jsonPrimitive?.content ?: "invalid", e["message"]?.jsonPrimitive?.content ?: "")
        }
        return r["ok"] ?: JsonNull
    }

    private fun save(what: SaveWhat, text: String) {
        val bytes = text.encodeToByteArray()
        for (l in listeners) l(SaveEvent(what, bytes))
    }

    /** After every call: once a catalogue is ready, warm the search index when quiet. */
    private fun warmLater() {
        warm?.cancel()
        warm = null
        if (!warmWanted) return
        warm = scope.launch {
            delay(WARM_AFTER_MS)
            warmWanted = false
            if (!closed) NativeBrain.call(handle, "warmSearch".encodeToByteArray(), "[]".encodeToByteArray())
        }
    }

    private suspend fun raw(method: String, vararg args: Any?): JsonElement {
        val a = JsonArray(args.map(::toJson)).toString().encodeToByteArray()
        val m = method.encodeToByteArray()
        return answer { NativeBrain.call(handle, m, a) }
    }

    private suspend inline fun <reified T> call(method: String, vararg args: Any?): T =
        json.decodeFromJsonElement(raw(method, *args))

    private suspend fun unit(method: String, vararg args: Any?) {
        raw(method, *args)
    }

    private fun toJson(a: Any?): JsonElement = when (a) {
        null -> JsonNull
        is JsonElement -> a
        is String -> JsonPrimitive(a)
        is Number -> JsonPrimitive(a)
        is Boolean -> JsonPrimitive(a)
        is Map<*, *> -> JsonObject(a.entries.associate { (k, v) -> k.toString() to toJson(v) })
        is List<*> -> JsonArray(a.map(::toJson))
        else -> throw IllegalArgumentException("Not a brain argument: ${a::class.simpleName}")
    }

    private fun othersAsText(others: List<ProviderLibrary>): List<Map<String, String?>> =
        others.map { mapOf("name" to it.name, "library" to it.library?.decodeToString()) }

    // ------------------------------------------------------------------ provider

    override suspend fun setLogin(login: Login) = unit("setLogin", json.encodeToJsonElement(login))
    override suspend fun clearLogin() = unit("clearLogin")
    override suspend fun requests(): ProviderRequests = call("requests")

    override suspend fun readAccount(text: String, tz: TzOffset): AccountCheck = call("readAccount", text, tz, nowSeconds())

    override suspend fun providerLine(state: ProviderState, tz: TzOffset): ProviderLine {
        val s = when (state) {
            ProviderState.Checking -> buildJsonObject { put("kind", "checking") }
            ProviderState.SignedOut -> buildJsonObject { put("kind", "signed-out") }
            ProviderState.Unreachable -> buildJsonObject { put("kind", "unreachable") }
            is ProviderState.Checked -> buildJsonObject {
                put("kind", "checked")
                put("check", json.encodeToJsonElement(state.check))
            }
        }
        return call("providerLine", s, tz, nowSeconds())
    }

    override suspend fun hostOf(server: String): String = call("hostOf", server)
    override suspend fun mask(text: String): String = call("mask", text)

    // ------------------------------------------------------------------ labels

    override suspend fun clockLabel(now: Seconds, tz: TzOffset): String = call("clockLabel", now, tz)
    override suspend fun syncedLabel(then: Seconds, now: Seconds, tz: TzOffset): String = call("syncedLabel", then, now, tz)

    // ------------------------------------------------------------------ catalogue

    override suspend fun readList(action: String, text: String): Int {
        val a = action.encodeToByteArray()
        val t = text.encodeToByteArray()
        return json.decodeFromJsonElement(answer { NativeBrain.readList(handle, a, t) })
    }

    override suspend fun buildCatalogue(now: Seconds): CatalogueSummary {
        val r: CatalogueSummary = call("buildCatalogue", now)
        withContext(dispatcher) { warmWanted = true; warmLater() }
        return r
    }

    override suspend fun saveCatalogue(): ByteArray = withContext(dispatcher) {
        if (closed) throw BrainException("invalid", "The brain was closed.")
        val b = NativeBrain.saveCatalogue(handle) ?: throw BrainException("invalid", "The brain stopped on this call.")
        if (b.isEmpty()) throw BrainException("no-catalogue", "There is no catalogue yet. Sync the provider's lists first.")
        b
    }

    override suspend fun loadCatalogue(bytes: ByteArray): CatalogueSummary? {
        val r: CatalogueSummary? = json.decodeFromJsonElement(answer { NativeBrain.loadCatalogue(handle, bytes) })
        if (r != null) withContext(dispatcher) { warmWanted = true; warmLater() }
        return r
    }

    override suspend fun summary(): CatalogueSummary? = call("summary")
    override suspend fun movedIds(ids: List<Id>): List<Id?> = call("movedIds", ids)

    // ------------------------------------------------------------------ browsing

    override suspend fun home(day: Long): Home = call("home", day)
    override suspend fun liveCategories(filters: Filters): List<LiveCategory> = call("liveCategories", filters)
    override suspend fun channels(category: String, filters: Filters, from: Int, count: Int): Page<ChannelRow> =
        call("channels", category, filters, from, count)
    override suspend fun channel(id: Id): ChannelRow = call("channel", id)
    override suspend fun filters(list: String, chosen: Filters): List<FilterInfo> = call("filters", list, chosen)
    override suspend fun filterValues(list: String, facet: String, chosen: Filters): List<FacetValue> =
        call("filterValues", list, facet, chosen)
    override suspend fun titles(list: String, chosen: Filters, from: Int, count: Int): Page<Tile> =
        call("titles", list, chosen, from, count)
    override suspend fun detail(id: Id, season: Int?): Detail = call("detail", id, season)
    override suspend fun episodesRequest(id: Id): String = call("episodesRequest", id)

    override suspend fun readEpisodes(id: Id, text: String) {
        val i = id.encodeToByteArray()
        val t = text.encodeToByteArray()
        answer { NativeBrain.readEpisodes(handle, i, t) }
    }

    override suspend fun myList(): List<Tile> = call("myList")

    // ------------------------------------------------------------------ search

    override suspend fun search(query: String): SearchResults? {
        val mine = newestSearch.incrementAndGet()
        return withContext(dispatcher) {
            // wait one turn, so a newer search sent meanwhile overtakes this one
            yield()
            if (newestSearch.get() != mine) return@withContext null
            val r: SearchResults? = call("search", query)
            if (newestSearch.get() != mine) null else r
        }
    }

    override suspend fun suggestions(year: Int): List<String> = call("suggestions", year)

    // ------------------------------------------------------------------ watch state

    override suspend fun savePosition(key: PosKey, pos: Double, len: Double, now: Seconds) = unit("savePosition", key, pos, len, now)
    override suspend fun startPosition(key: PosKey): Double = call("startPosition", key)
    override suspend fun progress(key: PosKey): Progress? = call("progress", key)
    override suspend fun nextEpisode(key: PosKey): PosKey? = call("nextEpisode", key)
    override suspend fun removeFromContinue(key: PosKey) = unit("removeFromContinue", key)
    override suspend fun watchedChannel(id: Id, version: Int, now: Seconds) = unit("watchedChannel", id, version, now)
    override suspend fun removeRecentChannel(id: Id) = unit("removeRecentChannel", id)
    override suspend fun history(): List<HistoryEntry> = call("history")
    override suspend fun clearHistory() = unit("clearHistory")

    // ------------------------------------------------------------------ My list, favourites

    override suspend fun setInMyList(id: Id, on: Boolean, now: Seconds): Boolean = call("setInMyList", id, on, now)
    override suspend fun isInMyList(id: Id): Boolean = call("isInMyList", id)
    override suspend fun setFavourite(id: Id, on: Boolean, now: Seconds): Boolean = call("setFavourite", id, on, now)
    override suspend fun isFavourite(id: Id): Boolean = call("isFavourite", id)
    override suspend fun favouriteChannels(): List<ChannelRow> = call("favouriteChannels")

    // ------------------------------------------------------------------ skip marks

    override suspend fun marks(id: Id): SkipMarks = call("marks", id)
    override suspend fun setIntro(id: Id, start: Double, end: Double) = unit("setIntro", id, start, end)
    override suspend fun setOutro(id: Id, fromEnd: Double) = unit("setOutro", id, fromEnd)
    override suspend fun clearMarks(id: Id) = unit("clearMarks", id)
    override suspend fun clearAllMarks() = unit("clearAllMarks")
    override suspend fun skipOffer(key: PosKey, pos: Double, len: Double): SkipOffer? = call("skipOffer", key, pos, len)

    // ------------------------------------------------------------------ posters

    override suspend fun posterLookup(id: Id): PosterLookup? = call("posterLookup", id)
    override suspend fun posterFromAnswer(id: Id, service: String, text: String): String? =
        call("posterFromAnswer", id, service, text)

    // ------------------------------------------------------------------ details

    override suspend fun loadDetails(text: String?) = withContext(dispatcher) {
        if (!closed) NativeBrain.loadDetails(handle, (text ?: "").encodeToByteArray())
    }
    override suspend fun detailsText(): String = withContext(dispatcher) {
        if (closed) throw BrainException("invalid", "The brain was closed.")
        (NativeBrain.detailsText(handle) ?: throw BrainException("invalid", "The brain stopped on this call.")).decodeToString()
    }
    override suspend fun detailsDue(list: String, now: Seconds, slow: Boolean): Boolean = call("detailsDue", list, now, slow)
    override suspend fun detailsBegin(list: String, now: Seconds, slow: Boolean): DetailsPlan = call("detailsBegin", list, now, slow)
    override suspend fun detailsQuestion(): DetailsQuestion? = call("detailsQuestion")
    override suspend fun detailsAnswer(answer: String?) = unit("detailsAnswer", answer)
    override suspend fun detailsOpen(name: String) = unit("detailsOpen", name)
    override suspend fun readPiece(piece: ByteArray) {
        answer { NativeBrain.readPiece(handle, piece) }
    }
    override suspend fun detailsClose() = unit("detailsClose")
    override suspend fun detailsEnd(now: Seconds): Boolean = call("detailsEnd", now)
    override suspend fun detailsStop() = unit("detailsStop")
    override suspend fun detailsFill() = unit("detailsFill")
    override suspend fun detailsLines(doing: String): List<String> = call("detailsLines", doing)
    override suspend fun badges(ids: List<Id>): List<List<String>> = call("badges", ids)

    // ------------------------------------------------------------------ matches

    override suspend fun loadMatches(text: String?) = unit("loadMatches", text)
    override suspend fun matchesDue(now: Seconds, days: Int, force: Boolean): MatchesDue = call("matchesDue", now, days, force)
    override suspend fun matchesFromAnswer(kind: String, text: String?, now: Seconds): MatchesRead = call("matchesFromAnswer", kind, text, now)
    override suspend fun matchesView(filter: String, now: Seconds, days: Int): MatchesView = call("matchesView", filter, now, days)
    override suspend fun logoSteps(filter: String, now: Seconds, days: Int, max: Int): List<LogoStep> = call("logoSteps", filter, now, days, max)
    override suspend fun logoFromAnswer(step: LogoStep, text: String?, now: Seconds): Int =
        call("logoFromAnswer", json.encodeToJsonElement(step), text, now)

    // ------------------------------------------------------------------ settings

    override suspend fun settings(): List<Setting> = call("settings")
    override suspend fun cycleSetting(key: String): String = call("cycleSetting", key)
    override suspend fun exportSettings(openName: String, others: List<ProviderLibrary>): String =
        call("exportSettings", openName, othersAsText(others))
    override suspend fun previewImport(text: String, openName: String, others: List<ProviderLibrary>): ImportPreview =
        call("previewImport", text, openName, othersAsText(others))

    override suspend fun mergeImport(text: String, openName: String, others: List<ProviderLibrary>): ImportResult {
        val r = raw("mergeImport", text, openName, othersAsText(others)).jsonObject
        return ImportResult(
            lines = r["lines"]?.jsonArray?.map { it.jsonPrimitive.content } ?: emptyList(),
            settings = (r["settings"]?.jsonPrimitive?.content ?: "").encodeToByteArray(),
            libraries = r["libraries"]?.jsonArray?.map {
                val o = it.jsonObject
                NamedLibrary(o["name"]!!.jsonPrimitive.content, o["library"]!!.jsonPrimitive.content.encodeToByteArray())
            } ?: emptyList(),
        )
    }

    // ------------------------------------------------------------------ the IPTViewer account

    override suspend fun accountEndpoints(base: String?) = unit("accountEndpoints", base)
    override suspend fun accountCheck(email: String, password: String): String? = call("accountCheck", email, password)
    override suspend fun accountRequest(kind: String, email: String, password: String): HttpRequest = call("accountRequest", kind, email, password)
    override suspend fun accountAnswer(kind: String, status: Int, body: String): AccountAnswer = call("accountAnswer", kind, status, body)
    override suspend fun accountSet(account: SyncAccount?) = unit("accountSet", account?.let { json.encodeToJsonElement(it) })
    override suspend fun syncPending(): Boolean = call("syncPending")
    override suspend fun syncStart(providers: List<SyncProvider>, open: String?): SyncNext =
        call("syncStart", json.encodeToJsonElement(providers), open)
    override suspend fun syncAnswer(status: Int, body: String, open: String?): SyncNext = call("syncAnswer", status, body, open)

    // ------------------------------------------------------------------ streams

    override suspend fun liveUrl(id: Id, version: Int): String = call("liveUrl", id, version)
    override suspend fun movieUrl(id: Id, copy: Int): String = call("movieUrl", id, copy)
    override suspend fun episodeUrl(key: PosKey): String = call("episodeUrl", key)

    // ------------------------------------------------------------------ saving

    override suspend fun loadLibrary(bytes: ByteArray?) = unit("loadLibrary", bytes?.decodeToString())
    override suspend fun loadSettings(bytes: ByteArray?) = unit("loadSettings", bytes?.decodeToString())

    override fun onSave(listener: (SaveEvent) -> Unit) {
        listeners += listener
    }

    /** Frees the brain once the calls already sent have answered. */
    override fun close() {
        scope.launch {
            if (closed) return@launch
            closed = true
            warm?.cancel()
            NativeBrain.free(handle)
            scope.cancel()
            executor.shutdown()
        }
    }
}
