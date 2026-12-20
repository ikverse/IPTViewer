// The stand-in Services on FakeBrain, FakePlayer and the platform fakes: made-up providers,
// a sync that counts up, the account check, an in-memory settings file. Every name and address
// here is invented; there is no real login anywhere. Call it from the main thread (FakeBrain is
// single-threaded).
package app.iptviewer.services

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.iptviewer.playback.PlayerWords
import app.iptviewer.playback.shelfOf
import app.iptviewer.core.FakeBrain
import app.iptviewer.core.Id
import app.iptviewer.core.ListActions
import app.iptviewer.core.Login
import app.iptviewer.core.PosKey
import app.iptviewer.core.ProviderLibrary
import app.iptviewer.core.ProviderState
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.FakeLoginStore
import app.iptviewer.core.platform.FakeNetwork
import app.iptviewer.core.platform.FakeSettingsFile
import app.iptviewer.nav.Route
import app.iptviewer.player.FakePlayer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch

class FakeServices(
    override val brain: FakeBrain = FakeBrain(),
    override val player: FakePlayer = FakePlayer(),
    val network: FakeNetwork = FakeNetwork(),
    private val logins: FakeLoginStore = FakeLoginStore(),
    val settingsFile: FakeSettingsFile = FakeSettingsFile(),
    /** made-up providers to start with; empty: the app opens on Sign in */
    seedProviders: Boolean = true,
    /** where the app opens (pictures and tests pick a screen); null: decided like the real app */
    private val startAt: Route? = null,
    /** how long each sync step waits, to see the bars move (0 in tests) */
    private val syncStepMs: Long = 250,
) : Services {
    override val version = "0.1.0"

    private class Saved(var info: ProviderInfo, var signedIn: Boolean)

    private val saved = LinkedHashMap<String, Saved>()
    private var openId: String? = null
    private var nextId = 1

    override val providers = MutableStateFlow<List<ProviderInfo>>(emptyList())
    override val openProvider = MutableStateFlow<ProviderInfo?>(null)
    override val online = MutableStateFlow(true)
    override val foundPosters = MutableStateFlow<Map<Id, String>>(emptyMap())
    override val recentSearches = MutableStateFlow(listOf("arabic comedy", "harbour"))
    override val videoSurface: (@Composable (Modifier) -> Unit)? = null

    private val noticeFlow = MutableSharedFlow<Notice>(extraBufferCapacity = 8)
    override val notices: Flow<Notice> = noticeFlow

    /** runs the stand-in refresh (made when first needed: the main thread's) */
    private val refreshScope by lazy { MainScope() }

    /** The refresh button; pictures set its look with `refreshButton.show`. */
    val refreshButton = RefreshButton({ refreshScope })
    override val refreshState: StateFlow<RefreshState> = refreshButton.state

    /** true: the stand-in refresh fails (to see the warning sign) */
    var refreshFails = false

    /** The stand-in background refresh: the button turns for 1.5 s, then a tick or a warning sign. */
    override fun refresh() {
        if (openId == null || refreshButton.busy) return
        refreshButton.started()
        refreshScope.launch {
            delay(1_500)
            val ok = !refreshFails && online.value
            refreshButton.ended(ok)
            noticeFlow.tryEmit(Notice.Say(if (ok) MSG_REFRESHED else MSG_REFRESH_FAILED))
            if (ok) noticeFlow.tryEmit(Notice.CatalogueChanged)
        }
    }

    private val frames = HashMap<PosKey, String>()

    init {
        network.onOnlineChange { online.value = it }
        if (seedProviders) {
            seed("Home", "http://provider.example:8080", "family", "Active until 14 June 2027", 1, "Last synced today at 20:58", true)
            seed("Holiday flat", "http://other.example", "flat", "Can't be reached", 2, "Last synced 3 days ago", true)
            openId = saved.keys.first()
            openProvider.value = saved.values.first().info
        }
    }

    private fun seed(name: String, address: String, user: String, status: String, tone: Int, synced: String, signedIn: Boolean) {
        val id = "p${nextId++}"
        saved[id] = Saved(ProviderInfo(id, name, status, tone, synced, address, user), signedIn)
        publish()
    }

    private fun publish() {
        providers.value = saved.values.map { it.info }
        openProvider.value = openId?.let { saved[it]?.info }
    }

    /** Pictures and tests: lose or get back the connection. */
    fun setOnline(on: Boolean) = network.setOnline(on)

    /**
     * Moves FakePlayer's clock four times a second, as a playing stream would. The debug app
     * starts it; tests drive the clock themselves.
     */
    fun runClock(scope: CoroutineScope): Job = scope.launch {
        while (isActive) {
            delay(250)
            player.advance(0.25)
        }
    }

    // ------------------------------------------------------------------ providers

    override suspend fun start(): Route {
        startAt?.let { return it }
        if (saved.isEmpty()) return Route.SignIn()
        val open = openId?.let { saved[it] } ?: return Route.Providers
        if (!open.signedIn) return Route.Providers
        return Route.Home
    }

    override suspend fun chooseProvider(id: String): Route {
        val p = saved[id] ?: return Route.Providers
        openId = id
        logins.load(id)?.let { brain.setLogin(it) }
        publish()
        if (!p.signedIn) p.signedIn = true
        return Route.Home
    }

    override suspend fun saveProvider(form: ProviderForm): String? {
        val address = form.address.trim()
        if (address.isEmpty()) return "Enter the provider's address."
        if (!address.startsWith("http://") && !address.startsWith("https://")) return "The address starts with http:// or https://."
        if (form.username.isBlank()) return "Enter the username."
        val old = form.id?.let { saved[it] }
        if (old == null && form.password.isEmpty()) return "Enter the password."
        // the fake account check: the made-up server "refused.example" says no
        if (address.contains("refused.example")) return "The provider did not accept this username and password."
        if (address.contains("unreachable.example")) return "Could not reach the provider. Check the address and your internet connection."
        val id = old?.info?.id ?: "p${nextId++}"
        val name = form.name.trim().ifEmpty { brain.hostOf(address) }
        val password = form.password.ifEmpty { logins.load(id)?.password ?: "" }
        logins.save(id, Login(address, form.username.trim(), password))
        val check = brain.readAccount("{\"user_info\":{\"auth\":1}}")
        val line = brain.providerLine(ProviderState.Checked(check))
        saved[id] = Saved(ProviderInfo(id, name, line.status, line.tone, old?.info?.synced ?: "", address, form.username.trim()), true)
        if (old == null) {
            openId = id
            brain.setLogin(Login(address, form.username.trim(), password))
        }
        publish()
        return null
    }

    override suspend fun removeProvider(id: String) {
        saved.remove(id)
        logins.remove(id)
        if (openId == id) openId = saved.keys.firstOrNull()
        publish()
    }

    override suspend fun signOut() {
        val id = openId ?: return
        logins.remove(id)
        brain.clearLogin()
        saved[id]?.let {
            it.signedIn = false
            it.info = it.info.copy(status = "Signed out", tone = 2)
        }
        publish()
    }

    override fun sync(refresh: Boolean): Flow<SyncState> = flow {
        val labels = listOf("Channels", "Movies", "Series")
        val totals = intArrayOf(0, 0, 0)
        val done = intArrayOf(0, 0, 0)
        fun steps(reading: Boolean, readDone: Boolean) = labels.indices.map { SyncStep(labels[it], done[it], totals[it], waiting = totals[it] == 0) } +
            SyncStep("Reading names and tags", if (readDone) 1 else 0, 0, waiting = !reading)
        emit(SyncState.Running(steps(false, false)))
        if (!online.value) {
            emit(SyncState.Failed("Could not reach the provider. Check the address and your internet connection."))
            return@flow
        }
        val counts = mapOf(ListActions.LIVE_STREAMS to 0, ListActions.VOD_STREAMS to 1, ListActions.SERIES to 2)
        for (action in ListActions.ALL) {
            val n = brain.readList(action, "[]")
            val i = counts[action] ?: continue
            totals[i] = n
            for (k in 1..n) {
                done[i] = k
                if (syncStepMs > 0) delay(syncStepMs / n.coerceAtLeast(1))
                emit(SyncState.Running(steps(false, false)))
            }
        }
        emit(SyncState.Running(steps(true, false)))
        if (syncStepMs > 0) delay(syncStepMs)
        brain.buildCatalogue(nowSeconds())
        emit(SyncState.Running(steps(true, true)))
        openId?.let { id -> saved[id]?.let { it.info = it.info.copy(synced = "Last synced today at 20:58") } }
        publish()
        emit(SyncState.Done)
    }

    override suspend fun expiredText(): String =
        "The provider says this account ended on 1 December 2026. Renew it with your provider, then try again."

    override suspend fun offlineLine(): String =
        "No internet · showing the catalogue saved today at 20:58. Playback needs a connection."

    // ------------------------------------------------------------------ settings

    override suspend fun settingsInfo(): SettingsInfo {
        val s = brain.summary()
        val synced = s?.lastSynced?.let { brain.syncedLabel(it, nowSeconds()) } ?: "Never"
        val counts = s?.let { " · ${it.channels} channels · ${it.movies} movies · ${it.series} series" } ?: ""
        return SettingsInfo(openProvider.value?.status ?: "", synced + counts, version)
    }

    private fun others(): List<ProviderLibrary> = saved.values.filter { it.info.id != openId }.map { ProviderLibrary(it.info.name, null) }

    override suspend fun exportSettings(): String {
        val text = brain.exportSettings(openProvider.value?.name ?: "", others())
        return if (settingsFile.export(text)) "Settings saved to IPTViewer-settings.json" else "Nothing was saved"
    }

    override suspend fun previewImport(): ImportOffer {
        val text = settingsFile.import() ?: return ImportOffer(emptyList(), "No file was chosen")
        return runCatching {
            val p = brain.previewImport(text, openProvider.value?.name ?: "", others())
            if (!p.changes) ImportOffer(emptyList(), "This file has nothing new") else ImportOffer(p.lines)
        }.getOrElse { ImportOffer(emptyList(), it.message ?: "This is not an IPTViewer settings file.") }
    }

    override suspend fun importSettings(): String {
        val text = settingsFile.import() ?: return "No file was chosen"
        return runCatching {
            brain.mergeImport(text, openProvider.value?.name ?: "", others())
            "Settings imported"
        }.getOrElse { it.message ?: "This is not an IPTViewer settings file." }
    }

    // ------------------------------------------------------------------ posters, pictures

    override fun wantPoster(id: Id) {
        // FakeBrain has no poster lookups (posterLookup answers null)
    }

    override fun leftOff(key: PosKey): String? = frames[key]

    // ------------------------------------------------------------------ playing

    override suspend fun loadEpisodes(seriesId: Id) {
        brain.readEpisodes(seriesId, "{}")
    }

    override suspend fun play(request: PlayRequest): PlayInfo = when (request.kind) {
        PlayKind.LIVE -> {
            val ch = brain.channel(request.id)
            val v = request.version.coerceIn(0, (ch.versions.size - 1).coerceAtLeast(0))
            val url = brain.liveUrl(ch.id, v)
            player.streams[url] = null
            val cat = request.category
            val shelf = brain.shelfOf(ch.id)
            PlayInfo(
                request = request.copy(version = v), url = url, start = 0.0,
                kicker = PlayerWords.liveKicker(ch.num, shelf, ch.versions.getOrNull(v)?.label),
                title = ch.name, videoTitle = ch.name, colour = ch.colour,
                versions = ch.versions.map { it.label }, version = v, key = null, titleId = ch.id,
                channel = ch, category = cat, shelf = shelf,
            )
        }
        PlayKind.MOVIE -> {
            val d = brain.detail(request.id)
            val url = brain.movieUrl(request.id, request.version)
            player.streams[url] = 5_856.0
            PlayInfo(
                request = request, url = url, start = brain.startPosition(request.id),
                kicker = d.meta, title = d.title, videoTitle = d.title, colour = d.colour,
                versions = d.copies.map { it.label }, version = request.version, key = request.id, titleId = request.id,
            )
        }
        PlayKind.EPISODE -> {
            val parts = request.id.split(':')
            val series = parts[0]
            val season = parts.getOrNull(1)?.toIntOrNull() ?: 1
            val ep = parts.getOrNull(2)?.toIntOrNull() ?: 1
            loadEpisodes(series)
            val d = brain.detail(series, season)
            val row = d.episodes.firstOrNull { it.key == request.id }
            val url = brain.episodeUrl(request.id)
            player.streams[url] = 2_530.0
            PlayInfo(
                request = request, url = url, start = brain.startPosition(request.id),
                kicker = "${d.title} · Season $season · Episode $ep", title = PlayerWords.episodeTitle(ep), videoTitle = d.title,
                colour = d.colour, versions = emptyList(), version = 0, key = request.id, titleId = series,
                seriesId = series, season = season, episode = ep,
            )
        }
    }

    override suspend fun keepFrame(key: PosKey) {
        // FakePlayer's frame is four bytes, not a picture: nothing to show
    }

    // ------------------------------------------------------------------ search

    override fun rememberSearch(query: String) {
        val q = query.trim()
        if (q.isEmpty()) return
        recentSearches.value = (listOf(q) + recentSearches.value.filter { !it.equals(q, ignoreCase = true) }).take(8)
    }

    override fun forgetSearches() {
        recentSearches.value = emptyList()
    }
}
