// The real Services: the Samsung app's joined parts (samsung/app/main.ts, providers.ts,
// account.ts, saving.ts, posters.ts, backup.ts, player.ts, adapter.ts) on the Android parts:
// the shared Rust brain (RustBrain), the network, the app's private files, the Keystore login
// store, the system file picker and the Media3 player.
//
// Start-up: settings, the providers and the open provider's login are read; its library and
// saved catalogue go into the brain; Home shows at once from the saved catalogue. The account is
// checked in the background. The catalogue is refreshed in the background (the refresh button
// turns meanwhile): the first time a provider is opened after the app starts, once it is a day
// old, and on demand (the refresh button, Settings › Refresh catalogue now). The loading-bars
// screen is only for a provider with no saved catalogue.
//
// The login: typed on the Sign in screen, checked with the provider, then kept in the LoginStore
// and in the brain. It is held in memory only while its provider is open. It is never written to
// a file other than the LoginStore's, never logged and never put in an error text.
package app.iptviewer.services

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.iptviewer.playback.PlayerWords
import app.iptviewer.playback.shelfOf
import app.iptviewer.core.AccountCheck
import app.iptviewer.core.AccountState
import app.iptviewer.core.Brain
import app.iptviewer.core.BrainException
import app.iptviewer.core.CatalogueSummary
import app.iptviewer.core.Id
import app.iptviewer.core.ListActions
import app.iptviewer.core.Login
import app.iptviewer.core.PosKey
import app.iptviewer.core.ProviderLibrary
import app.iptviewer.core.ProviderLine
import app.iptviewer.core.ProviderRequests
import app.iptviewer.core.ProviderState
import app.iptviewer.core.SaveEvent
import app.iptviewer.core.SaveWhat
import app.iptviewer.core.SettingKeys
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.LoginStore
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.PlatformException
import app.iptviewer.core.platform.SettingsFile
import app.iptviewer.core.platform.Storage
import app.iptviewer.core.platform.TextKey
import app.iptviewer.nav.Route
import app.iptviewer.player.Player
import app.iptviewer.player.TrackPreferences
import java.io.File
import java.util.concurrent.atomic.AtomicIntegerArray
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.contentOrNull

// The PC's words (pc/crates/app/src/app.rs), as the Samsung app has them
const val MSG_REFUSED_FALLBACK = "The provider did not accept this username and password."
const val MSG_UNREACHABLE = "Could not reach the provider. Check the address and your internet connection."
const val MSG_UNREADABLE = "The provider's answer could not be read. Check the address."
const val MSG_REFRESH_FAILED = "Couldn't refresh. Your saved catalogue is still here."
const val MSG_NO_PASSWORD = "This provider has no saved password. Enter it."
const val MSG_LOGIN_NOT_SAVED = "The login could not be saved on this phone."
const val MSG_EXPIRED_NO_DATE = "The provider says this account has ended. Renew it with your provider, then try again."
const val MSG_NO_LISTS = "The lists could not be downloaded. Check your internet connection, then sign in again."
const val MSG_MISSING = "Enter the provider address and username."
const val MSG_NO_PASSWORD_TYPED = "Enter the password."

// The core's words (core/src/backup.rs)
private const val FILE_NAME = SettingsFile.FILE_NAME
private const val NOTHING_NEW = "Nothing new in this settings file."
private const val IMPORTED = "Settings imported"
private const val NOT_SAVED = "The settings file could not be saved."
private const val NOT_READ = "The settings file could not be read."
private const val NO_FILE = "No file was chosen"

/** The app-wide storage key of the shared settings (as on Samsung). */
const val SETTINGS_KEY = "settings"
const val RECENT_KEY = "recentSearches"

class RealServices(
    brain: Brain,
    override val player: Player,
    private val network: Network,
    private val storage: Storage,
    private val logins: LoginStore,
    /** where the provider folders are (files/iptviewer): the left-off pictures go in them */
    filesRoot: File,
    /** runs the background work: the account checks, the daily refresh, the saving, the posters */
    private val scope: CoroutineScope,
    override val version: String = "1.0.0",
    /** Settings › Preferred audio and Subtitles by default, handed to the player before a stream opens */
    private val trackPreferences: (TrackPreferences) -> Unit = {},
    override val videoSurface: (@Composable (Modifier) -> Unit)? = null,
    /** false in tests: no daily refresh clock */
    private val background: Boolean = true,
    posterGapMs: Long = Posters.GAP_MS,
    /** how long the refresh button's tick or warning sign shows */
    refreshRestMs: Long = 3_000,
    /** how long after the player is left a refresh it stopped runs again */
    private val againMs: Long = 2_000,
    /** the title database packed in the app; null: no missing details are looked up */
    titles: Titles? = null,
) : Services {
    private val inner = brain
    private val frames = Frames(filesRoot)
    private val posterFrames = Frames(filesRoot, "posters")

    /** The brain the screens use: the real one, with the left-off pictures following their positions. */
    override val brain: Brain = object : Brain by inner {
        override suspend fun removeFromContinue(key: PosKey) {
            inner.removeFromContinue(key)
            frames.remove(key)
        }

        override suspend fun clearHistory() {
            inner.clearHistory()
            frames.removeAll()
        }
    }

    /** The file picker: made by the activity (it needs one) and handed here while it lives. */
    @Volatile
    var settingsFile: SettingsFile? = null

    private val saved = SavedProviders(storage)

    /** The IPTViewer account and its sync (Cloud.kt). */
    private val cloud = Cloud(inner, network, logins, saved, scope, object : CloudHost {
        override fun openName(): String? = current?.let { saved.get(it)?.name?.trim() }
        override suspend fun forgetFromAccount(id: String) = drop(id, keepData = true)
        override suspend fun providersChanged(firstStart: Boolean) {
            publish()
            // a login that came from the account (2026-12-20): ask that provider about its account
            scope.launch {
                for (p in saved.list.toList()) {
                    if (p.id == current || synchronized(statuses) { statuses.containsKey(p.id) || checking.containsKey(p.id) }) continue
                    val l = runCatching { logins.load(p.id) }.getOrNull() ?: continue
                    checkStatus(p.id, l)
                }
            }
        }
        override fun libraryChanged() {
            noticeFlow.tryEmit(Notice.CatalogueChanged)
        }

        override fun say(text: String) {
            noticeFlow.tryEmit(Notice.Say(text))
        }
    })
    private val posters = Posters(inner, network, storage, scope, busy = { player.isOpen() }, gapMs = posterGapMs)
    private val details = Details(
        inner, network, storage, titles, File(filesRoot, "details"),
        playing = { player.isOpen() }, catalogue = { summary }, found = { noticeFlow.tryEmit(Notice.DetailsFound) },
    )
    private val matches = Matches(
        inner, network, scope, filesRoot,
        busy = { player.isOpen() },
        on = { runCatching { inner.settings().firstOrNull { it.key == SettingKeys.MATCHES }?.value != "Off" }.getOrDefault(true) },
        ready = { summary != null },
    )

    override val providers = MutableStateFlow<List<ProviderInfo>>(emptyList())
    override val openProvider = MutableStateFlow<ProviderInfo?>(null)
    override val online = MutableStateFlow(network.online())
    override val foundPosters: StateFlow<Map<Id, String>> = posters.byId
    override val matchesVersion: StateFlow<Int> get() = matches.version

    override fun matchesShown(filter: String) = matches.shown(filter)

    override fun matchesNow() {
        scope.launch { runCatching { matches.run(force = true) } }
    }

    override fun teamLogo(url: String): String? = matches.logo(url)

    /** For the tests: Live TV › Matches downloads what is due now ([force]: the schedule). */
    suspend fun matchesTick(force: Boolean): Boolean = matches.run(force)

    override val detailsVersion: StateFlow<Int> get() = details.version

    /** For the tests: looks up what is due now. */
    suspend fun detailsTurn(): Details.Turn = details.turn()

    /** For the tests: the logo lookups and pictures asked for so far are done. */
    suspend fun matchesIdle() = matches.idle()
    override val recentSearches = MutableStateFlow<List<String>>(emptyList())
    private val noticeFlow = MutableSharedFlow<Notice>(extraBufferCapacity = 8)
    override val notices: Flow<Notice> = noticeFlow

    /** The refresh button's state (public for the tests). */
    val refreshButton = RefreshButton({ scope }, refreshRestMs)
    override val refreshState: StateFlow<RefreshState> = refreshButton.state

    /** the providers refreshed (or being refreshed) since the app started */
    private val refreshed: MutableSet<String> = java.util.Collections.synchronizedSet(HashSet())

    /** the refresh on opening, kept so the tests can wait for it */
    @Volatile
    private var openingRefresh: Job? = null

    /** start-up's background work (the account checks, then the refresh on opening) */
    @Volatile
    private var startWork: Job? = null

    // ------------------------------------------------------------------ the open provider

    /** the open provider's id */
    @Volatile
    var current: String? = null
        private set

    @Volatile
    private var login: Login? = null

    @Volatile
    private var summary: CatalogueSummary? = null

    @Volatile
    private var check: AccountCheck? = null

    /** the account check that ended the last sign-in or sync with "expired" (for the Expired screen) */
    @Volatile
    private var expiredCheck: AccountCheck? = null

    private val statuses = HashMap<String, ProviderLine>()
    private val checking = HashMap<String, Int>()
    private var checkNo = 0
    private var openNo = 0

    /** series whose episode lists were read since the catalogue was loaded */
    private val episodesRead = HashSet<Id>()

    /** The brain holds one login: swapping it for another provider's check never meets another call. */
    private val loginLock = Mutex()

    /** A sync running (the screen's or the background one); its number drops reports of an older one. */
    private val syncLock = Mutex()
    private var jobNo = 0
    private var nextQuietTry = 0L

    @Volatile
    override var screens: Screens? = null

    /** The background refreshes so far: a newer one takes the place of one the player stopped. */
    private var quietNo = 0

    /** A refresh stopped for the player: its lists would replace the ones it plays from, and its
     *  downloads take the stream's bandwidth. */
    private class StoppedForPlayer : Exception()

    private fun playing() = player.isOpen() || screens?.playing == true

    /** the file read by the first Import press, waiting for the second */
    private var pendingImport: String? = null

    /** Writes, in the order the brain asked for them. */
    private val writes = Channel<suspend () -> Unit>(Channel.UNLIMITED)
    private var daily: Job? = null

    init {
        scope.launch { for (w in writes) runCatching { w() } }
        inner.onSave(::onSave)
        network.onOnlineChange { online.value = it }
    }

    // ------------------------------------------------------------------ saving

    private fun onSave(e: SaveEvent) {
        // the brain writes both as JSON text; called on the brain's thread: hand over and return
        val text = e.bytes.decodeToString()
        if (e.what == SaveWhat.SETTINGS) {
            writes.trySend { storage.saveApp(SETTINGS_KEY, text) }
            return
        }
        if (e.what == SaveWhat.MATCHES) {
            writes.trySend { storage.saveApp(MATCHES_KEY, text) }
            return
        }
        val id = current ?: return
        writes.trySend { storage.saveText(id, TextKey.LIBRARY, text) }
    }

    /** Waits until every write asked for so far is on disk. */
    suspend fun flush() {
        val done = kotlinx.coroutines.CompletableDeferred<Unit>()
        writes.send { done.complete(Unit) }
        done.await()
        posters.flush()
    }

    // ------------------------------------------------------------------ start-up

    override suspend fun start(): Route {
        runCatching { inner.loadSettings(storage.loadApp(SETTINGS_KEY)?.encodeToByteArray()) }
        runCatching { inner.loadMatches(storage.loadApp(MATCHES_KEY)) }
        saved.load()
        loadRecent()
        cloud.start()
        if (background) startDaily()
        val last = saved.lastOpen() ?: saved.list.firstOrNull()?.id
        if (last == null) {
            publish()
            // signed in to the account but no provider here yet: they come with the sync
            cloud.sync()
            return Route.SignIn()
        }
        val hasLogin = runCatching { logins.load(last) }.getOrNull() != null
        val to = if (hasLogin) open(last) else Route.Providers
        if (!hasLogin) {
            current = null
            cloud.sync()
        }
        publish()
        startWork = scope.launch {
            checkOpen()
            if (to == Route.Home) refreshOnOpening()
            matches.run(force = true)
            for (p in saved.list.toList()) if (p.id != current) checkStatus(p.id, runCatching { logins.load(p.id) }.getOrNull())
        }
        return to
    }

    private suspend fun useLogin(l: Login?) {
        login = l
        if (l != null) {
            network.hideInErrors(listOf(l.username, l.password))
            inner.setLogin(l)
        } else {
            inner.clearLogin()
        }
    }

    /** Opens a provider: its login, library and saved catalogue. Says where to go next. */
    private suspend fun open(id: String): Route {
        val mine = ++openNo
        jobNo++ // reports of a sync still running for the provider open before are dropped
        current = id
        check = null
        summary = null
        episodesRead.clear()
        runCatching { saved.setLastOpen(id) }
        val l = runCatching { logins.load(id) }.getOrNull()
        loginLock.withLock { useLogin(l) }
        runCatching { inner.loadLibrary(storage.loadText(id, TextKey.LIBRARY)?.encodeToByteArray()) }
        details.load() // before the first catalogue, which it fills in
        val bytes = runCatching { storage.loadCatalogue(id) }.getOrNull()
        val sum = bytes?.let { runCatching { inner.loadCatalogue(it) }.getOrNull() }
        if (mine == openNo) summary = sum
        posters.open(id)
        posterFrames.open(id) { emptyList() }
        frames.open(id) { runCatching { inner.history().map { it.key } }.getOrDefault(emptyList()) }
        publish()
        // its lists from the IPTViewer account
        if (mine == openNo) cloud.sync()
        return when {
            login == null -> Route.SignIn(editId = id, canGoBack = true, again = true)
            summary == null -> Route.Sync()
            else -> Route.Home
        }
    }

    override suspend fun chooseProvider(id: String): Route {
        val to = if (current == id && login != null) {
            if (summary != null) Route.Home else Route.Sync()
        } else {
            open(id).also { checkOpen() }
        }
        if (to == Route.Home) refreshOnOpening()
        if (to == Route.Home) matchesNow()
        return to
    }

    /** Opened for the first time since the app started: its catalogue is refreshed in the background. */
    private fun refreshOnOpening() {
        val id = current ?: return
        if (login == null || summary == null || !refreshed.add(id)) return
        openingRefresh = scope.launch { refreshQuietly(say = false) }
    }

    /** Waits for start-up's background work and the refresh on opening to end (tests). */
    suspend fun openingRefreshIdle() {
        startWork?.join()
        openingRefresh?.join()
    }

    // ------------------------------------------------------------------ the Providers screen

    private suspend fun publish() {
        val now = nowSeconds()
        val rows = saved.list.toList().map { p ->
            val l = runCatching { logins.load(p.id) }.getOrNull()
            val line = synchronized(statuses) { statuses[p.id] } ?: runCatching { inner.providerLine(ProviderState.Checking) }.getOrNull() ?: ProviderLine("Checking…", 0)
            val synced = p.lastSynced?.let { t -> runCatching { syncedLine(inner.syncedLabel(t, now)) }.getOrDefault("") } ?: ""
            // from the IPTViewer account, its password not typed on this phone yet
            val fromAccount = l == null && p.username.isNotEmpty()
            ProviderInfo(
                p.id, p.name, if (fromAccount) MSG_ENTER_PASSWORD else line.status, if (fromAccount) 0 else line.tone,
                synced, p.server, l?.username ?: p.username,
            )
        }
        providers.value = rows
        openProvider.value = rows.firstOrNull { it.id == current }
    }

    /** Asks the open provider about its account in the background; an ended account opens the Expired screen. */
    private suspend fun checkOpen() {
        val id = current ?: return
        val c = checkStatus(id, login) ?: return
        if (id == current && c.state == AccountState.EXPIRED) {
            expiredCheck = c
            noticeFlow.tryEmit(Notice.Expired)
        }
    }

    /** The account check behind a provider's status line; an answer overtaken by a newer check is dropped. */
    private suspend fun checkStatus(id: String, l: Login?): AccountCheck? {
        val no = synchronized(statuses) { (++checkNo).also { checking[id] = it } }
        suspend fun done(line: ProviderLine, c: AccountCheck?) {
            val mine = synchronized(statuses) {
                if (checking[id] != no) false else {
                    checking.remove(id)
                    statuses[id] = line
                    true
                }
            }
            if (!mine) return
            if (c != null && id == current) check = c
            publish()
        }
        if (l == null) {
            done(runCatching { inner.providerLine(ProviderState.SignedOut) }.getOrDefault(ProviderLine("Signed out", 2)), null)
            return null
        }
        return try {
            val reqs = requestsFor(l)
            val text = network.getText(reqs.account, CHECK_MS)
            val c = inner.readAccount(text)
            done(inner.providerLine(ProviderState.Checked(c)), c)
            c
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            done(runCatching { inner.providerLine(ProviderState.Unreachable) }.getOrDefault(ProviderLine("Can't be reached", 2)), null)
            null
        }
    }

    /** The provider addresses for any login: the brain is given it, asked, and given the open one back. */
    private suspend fun requestsFor(l: Login): ProviderRequests = loginLock.withLock {
        network.hideInErrors(listOf(l.username, l.password))
        if (l == login) return@withLock inner.requests()
        try {
            inner.setLogin(l)
            inner.requests()
        } finally {
            val back = login
            if (back != null) inner.setLogin(back) else inner.clearLogin()
        }
    }

    /** Checks a typed login with the provider: the account check, or the words to show. */
    private suspend fun checkLogin(l: Login): Pair<AccountCheck?, String?> {
        val text = try {
            network.getText(requestsFor(l).account, CHECK_MS)
        } catch (e: CancellationException) {
            throw e
        } catch (e: PlatformException) {
            return null to MSG_UNREACHABLE
        } catch (e: Exception) {
            return null to MSG_UNREADABLE
        }
        val c = try {
            inner.readAccount(text)
        } catch (e: BrainException) {
            return null to MSG_UNREADABLE
        }
        if (c.state == AccountState.REFUSED) return null to c.refusedText.ifEmpty { MSG_REFUSED_FALLBACK }
        return c to null
    }

    // ------------------------------------------------------------------ Sign in and Edit

    override suspend fun saveProvider(form: ProviderForm): String? {
        val server = form.address.trim()
        val username = form.username.trim()
        if (server.isEmpty() || username.isEmpty()) return MSG_MISSING
        return if (form.id != null) edit(form.id, form.name, server, username, form.password) else signIn(form.name, server, username, form.password)
    }

    /** A new provider: kept only if the provider accepts the login. */
    private suspend fun signIn(name: String, server: String, username: String, password: String): String? {
        if (password.isEmpty()) return MSG_NO_PASSWORD_TYPED
        val l = Login(server, username, password)
        val (c, error) = checkLogin(l)
        if (error != null) return error
        if (c!!.state == AccountState.EXPIRED) {
            // as on the PC: the account has ended, nothing is kept
            expiredCheck = c
            noticeFlow.tryEmit(Notice.Expired)
            return ""
        }
        val id = saved.newId()
        try {
            logins.save(id, l)
        } catch (e: Exception) {
            return MSG_LOGIN_NOT_SAVED
        }
        val host = runCatching { inner.hostOf(server) }.getOrDefault("")
        saved.list += SavedProvider(id, name.trim().ifEmpty { host.ifEmpty { "My provider" } }, server, null, at = System.currentTimeMillis())
        saved.save()
        cloud.sync()
        val line = inner.providerLine(ProviderState.Checked(c))
        synchronized(statuses) { statuses[id] = line }
        open(id)
        check = c
        publish()
        return null
    }

    /** Edit: a new name alone is saved at once; a changed address, username or password is checked first. */
    private suspend fun edit(id: String, name: String, server: String, username: String, typed: String): String? {
        val p = saved.get(id) ?: return "This provider is no longer saved."
        val old = runCatching { logins.load(id) }.getOrNull()
        if (old != null) network.hideInErrors(listOf(old.username, old.password))
        val password = typed.ifEmpty { old?.password ?: return MSG_NO_PASSWORD }
        val l = Login(server, username, password)
        if (l != old) {
            val (c, error) = checkLogin(l)
            if (error != null) return error
            try {
                logins.save(id, l)
            } catch (e: Exception) {
                return MSG_LOGIN_NOT_SAVED
            }
            val line = inner.providerLine(ProviderState.Checked(c!!))
            synchronized(statuses) {
                checking.remove(id)
                statuses[id] = line
            }
            if (current == id) {
                loginLock.withLock { useLogin(l) }
                check = c
            }
            p.server = server
        }
        val oldName = p.name.trim()
        p.name = name.trim().ifEmpty { p.name }
        p.at = System.currentTimeMillis()
        if (oldName != p.name.trim()) saved.noteRemoved(oldName, p.at)
        saved.save()
        publish()
        cloud.sync()
        return null
    }

    override suspend fun signOut() {
        val id = current ?: return
        jobNo++
        synchronized(statuses) {
            statuses.remove(id)
            checking.remove(id)
        }
        check = null
        runCatching { logins.remove(id) }
        loginLock.withLock { useLogin(null) }
        val line = runCatching { inner.providerLine(ProviderState.SignedOut) }.getOrDefault(ProviderLine("Signed out", 2))
        synchronized(statuses) { statuses[id] = line }
        publish()
    }

    /** Remove: its login, catalogue, library, left-off pictures and found posters go. */
    override suspend fun removeProvider(id: String) {
        saved.get(id)?.let { saved.noteRemoved(it.name, System.currentTimeMillis()) }
        drop(id, keepData = false)
        cloud.sync()
    }

    /** A provider leaves the list; [keepData]: removed on another device, so its lists stay here. */
    private suspend fun drop(id: String, keepData: Boolean) {
        if (current == id) {
            jobNo++
            openNo++
            current = null
            summary = null
            check = null
            loginLock.withLock { useLogin(null) }
            posters.open(null)
            frames.open(null) { emptyList() }
            posterFrames.open(null) { emptyList() }
        }
        synchronized(statuses) {
            statuses.remove(id)
            checking.remove(id)
        }
        runCatching { logins.remove(id) }
        if (!keepData) {
            runCatching { storage.removeProvider(id) }
            posters.forget(id)
        }
        saved.remove(id)
        publish()
    }

    // ------------------------------------------------------------------ syncing

    override fun refresh() {
        if (current == null || login == null || refreshButton.busy) return
        scope.launch { refreshQuietly(say = true) }
    }

    /**
     * A refresh in the background, shown on the refresh button. [say]: asked for by the user, so it
     * ends with a toast (and an ended account opens the Expired screen); the app's own is quiet.
     * False when it was dropped or not started.
     */
    private suspend fun refreshQuietly(say: Boolean): Boolean {
        val id = current ?: return false
        val opened = openNo
        val mine = ++quietNo
        refreshButton.started()
        val end = runCatching { runSync(quiet = true) { } }.getOrElse {
            refreshButton.dropped()
            if (it is StoppedForPlayer) {
                scope.launch {
                    do {
                        while (playing()) delay(againMs / 4)
                        delay(againMs)
                    } while (playing())
                    if (mine == quietNo && opened == openNo && login != null) refreshQuietly(say)
                }
                return false
            }
            if (it is CancellationException) throw it
            return false
        }
        if (id != current || opened != openNo || login == null) {
            refreshButton.dropped()
            return false
        }
        when (end) {
            SyncState.Done -> {
                refreshButton.ended(true)
                if (say) noticeFlow.tryEmit(Notice.Say(MSG_REFRESHED))
            }
            SyncState.Expired -> {
                // the app's own refresh leaves it for later; asked for, the Expired screen shows
                refreshButton.dropped()
                if (say) noticeFlow.tryEmit(Notice.Expired)
            }
            else -> {
                refreshButton.ended(false)
                if (say) noticeFlow.tryEmit(Notice.Say(MSG_REFRESH_FAILED))
            }
        }
        return true
    }

    override fun sync(refresh: Boolean): Flow<SyncState> = channelFlow {
        val end = runSync(quiet = false) { send(SyncState.Running(it)) }
        send(end)
    }

    /**
     * One sync of the open provider: the account check, the six lists, the catalogue built and
     * saved. [quiet]: in the background, nothing shown but a changed catalogue; it ends Done,
     * Expired or Failed, and the catalogue already there stays whatever happens.
     */
    private suspend fun runSync(quiet: Boolean, step: suspend (List<SyncStep>) -> Unit): SyncState = syncLock.withLock {
        val mine = ++jobNo
        val id = current
        val had = summary != null
        val labels = listOf("Channels", "Movies", "Series", "Reading names and tags")
        // the lists come at the same time: per row, its two lists (categories and streams) read,
        // the streams' count, and the bytes each list has brought so far
        val rowOf = mapOf(
            ListActions.LIVE_CATEGORIES to 0, ListActions.LIVE_STREAMS to 0,
            ListActions.VOD_CATEGORIES to 1, ListActions.VOD_STREAMS to 1,
            ListActions.SERIES_CATEGORIES to 2, ListActions.SERIES to 2,
        )
        val streams = setOf(ListActions.LIVE_STREAMS, ListActions.VOD_STREAMS, ListActions.SERIES)
        val read = AtomicIntegerArray(3)
        val counts = AtomicIntegerArray(3)
        val bytes = java.util.concurrent.ConcurrentHashMap<String, Long>()
        var reading = false
        var readDone = false
        suspend fun show() {
            if (quiet || mine != jobNo) return
            val rows = (0..2).map { r ->
                val n = counts.get(r)
                val finished = read.get(r) >= 2
                val got = rowOf.filterValues { it == r }.keys.sumOf { bytes[it] ?: 0L }
                SyncStep(labels[r], if (finished) n else 0, if (finished) n else 0, waiting = !finished && got == 0L, bytes = if (!finished && got > 0L) got else null)
            }
            step(rows + SyncStep(labels[3], if (readDone) 1 else 0, 0, waiting = !reading && !readDone))
        }
        fun stale() = mine != jobNo || id != current
        fun stopIfPlaying() {
            if (quiet && playing()) throw StoppedForPlayer()
        }
        if (id != null) refreshed += id
        fun failed(net: Boolean, lists: Boolean = false): SyncState {
            if (net) online.value = network.online()
            if (quiet) {
                nextQuietTry = nowSeconds() + RETRY_AFTER
                return SyncState.Failed(MSG_REFRESH_FAILED)
            }
            // the PC's words when the lists themselves did not come
            return SyncState.Failed(if (had) MSG_REFRESH_FAILED else if (lists) MSG_NO_LISTS else if (net) MSG_UNREACHABLE else MSG_UNREADABLE)
        }
        if (id == null || login == null) return@withLock SyncState.Failed(MSG_UNREACHABLE)
        stopIfPlaying()
        show()

        val reqs: ProviderRequests
        val c: AccountCheck
        try {
            reqs = loginLock.withLock { inner.requests() }
            c = inner.readAccount(network.getText(reqs.account, CHECK_MS))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            return@withLock if (stale()) SyncState.Failed(MSG_REFRESH_FAILED) else failed(e is PlatformException)
        }
        if (stale()) return@withLock SyncState.Failed(MSG_REFRESH_FAILED)
        stopIfPlaying()
        check = c
        val line = runCatching { inner.providerLine(ProviderState.Checked(c)) }.getOrDefault(ProviderLine(c.accountLine, 1))
        synchronized(statuses) { statuses[id] = line }
        if (c.state == AccountState.EXPIRED) {
            expiredCheck = c
            return@withLock SyncState.Expired
        }
        if (c.state == AccountState.REFUSED) return@withLock if (quiet) failed(false) else SyncState.Failed(c.refusedText.ifEmpty { MSG_REFUSED_FALLBACK })

        // the six lists are asked for at the same time: a slow one no longer holds up the others.
        // Each is read into the brain as it comes, one at a time; the first that fails stops the rest.
        val oneReader = Mutex()
        try {
            coroutineScope {
                val ticker = launch {
                    while (isActive) {
                        delay(PROGRESS_MS)
                        stopIfPlaying()
                        show()
                    }
                }
                reqs.lists.map { l ->
                    async {
                        val text = network.getText(l.url, LIST_MS, emptyMap()) { b -> bytes[l.action] = b }
                        oneReader.withLock {
                            if (stale()) return@withLock
                            val n = inner.readList(l.action, text)
                            val r = rowOf[l.action]
                            if (r != null) {
                                if (l.action in streams) counts.set(r, n)
                                read.incrementAndGet(r)
                            }
                        }
                        show()
                    }
                }.awaitAll()
                ticker.cancel()
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: StoppedForPlayer) {
            throw e
        } catch (e: Exception) {
            return@withLock if (stale()) SyncState.Failed(MSG_REFRESH_FAILED) else failed(e is PlatformException, lists = true)
        }
        if (stale()) return@withLock SyncState.Failed(MSG_REFRESH_FAILED)
        reading = true
        show()

        try {
            val replace: suspend () -> Moved? = {
                stopIfPlaying()
                val sum = inner.buildCatalogue(nowSeconds())
                if (stale()) null else {
                    summary = sum
                    synchronized(episodesRead) { episodesRead.clear() }
                    // the same lists: the ids and the posters found stay
                    if (quiet && had && !sum.changed) null else {
                        posters.catalogueChanged();
                        { ids: List<Id> -> inner.movedIds(ids) }
                    }
                }
            }
            val s = screens
            if (quiet && s != null) s.replaceLists(replace) else replace()
            if (stale()) return@withLock SyncState.Failed(MSG_REFRESH_FAILED)
            readDone = true
            show()
            storage.saveCatalogue(id, inner.saveCatalogue())
            saved.get(id)?.let {
                it.lastSynced = summary?.lastSynced
                saved.save()
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: StoppedForPlayer) {
            throw e
        } catch (e: Exception) {
            // the catalogue could not be saved on this phone: it is still used until the app ends
            if (summary == null || stale()) return@withLock failed(false)
        }
        publish()
        scope.launch { matches.run(force = true) }
        SyncState.Done
    }

    /** Once a minute: the daily refresh, in the background, once the catalogue is a day old (not while playing). */
    private fun startDaily() {
        if (daily?.isActive == true) return
        daily = scope.launch {
            launch { details.run() }
            delay(5_000)
            while (isActive) {
                tick()
                runCatching { cloud.tick() }
                runCatching { matches.run(force = false) }
                delay(60_000)
            }
        }
    }

    /** One look at the clock: refreshes when the catalogue is a day old. Public for the tests. */
    suspend fun tick(): Boolean {
        val p = current?.let { saved.get(it) } ?: return false
        val synced = p.lastSynced ?: return false
        val t = nowSeconds()
        if (login == null || syncLock.isLocked || t - synced < DAILY || t < nextQuietTry || playing() || !network.online()) return false
        return refreshQuietly(say = false)
    }

    override suspend fun expiredText(): String =
        (expiredCheck ?: check)?.expiredSentence?.takeIf { it.isNotEmpty() } ?: MSG_EXPIRED_NO_DATE

    // ------------------------------------------------------------------ online

    override suspend fun offlineLine(): String {
        val at = summary?.lastSynced ?: return "No internet. Playback needs a connection."
        val label = runCatching { inner.syncedLabel(at, nowSeconds()) }.getOrNull() ?: return "No internet. Playback needs a connection."
        return "No internet · showing the catalogue saved ${syncedLine(label).removePrefix("Last synced ")}. Playback needs a connection."
    }

    // ------------------------------------------------------------------ settings

    override suspend fun settingsInfo(): SettingsInfo {
        val s = summary ?: runCatching { inner.summary() }.getOrNull()
        val synced = s?.lastSynced?.let { runCatching { inner.syncedLabel(it, nowSeconds()) }.getOrNull() } ?: "Never"
        val counts = s?.let { " · ${it.channels} channels · ${it.movies} movies · ${it.series} series" } ?: ""
        val account = check?.accountLine ?: if (login != null) "Checking…" else "Signed out"
        return SettingsInfo(account, synced + counts, version, cloud.email, cloud.line(), details.lines())
    }

    // ------------------------------------------------------------------ the IPTViewer account

    override suspend fun accountSignIn(email: String, password: String, create: Boolean): String? = cloud.signIn(email, password, create)

    override suspend fun accountForgot(email: String): Pair<Boolean, String> = cloud.forgot(email)

    override val accountEmail: String? get() = cloud.email

    override fun syncNow() = cloud.sync()

    override suspend fun accountSignOut() = cloud.signOut()

    override val accountVersion: StateFlow<Int> get() = cloud.version

    /** For the tests: the account's minute tick, and waiting for the syncs asked for so far. */
    suspend fun cloudTick() = cloud.tick()

    suspend fun cloudIdle() = cloud.idle()

    private fun openName(): String = current?.let { saved.get(it)?.name } ?: ""

    /** The providers not open now, with what is saved for each. */
    private suspend fun others(): List<ProviderLibrary> = saved.list.filter { it.id != current }.map {
        ProviderLibrary(it.name, runCatching { storage.loadText(it.id, TextKey.LIBRARY) }.getOrNull()?.encodeToByteArray())
    }

    override suspend fun exportSettings(): String {
        pendingImport = null
        val file = settingsFile ?: return NOT_SAVED
        return try {
            val text = inner.exportSettings(openName(), others())
            if (file.export(text)) "Settings saved to $FILE_NAME" else "Nothing was saved"
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            NOT_SAVED
        }
    }

    override suspend fun previewImport(): ImportOffer {
        pendingImport = null
        val file = settingsFile ?: return ImportOffer(emptyList(), NOT_READ)
        val text = try {
            file.import() ?: return ImportOffer(emptyList(), NO_FILE)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            return ImportOffer(emptyList(), NOT_READ)
        }
        return try {
            val r = inner.previewImport(text, openName(), others())
            if (!r.changes) return ImportOffer(emptyList(), NOTHING_NEW)
            pendingImport = text
            ImportOffer(r.lines)
        } catch (e: BrainException) {
            // "This is not an IPTViewer settings file." or "… from a newer IPTViewer."
            ImportOffer(emptyList(), e.message?.ifEmpty { null } ?: NOT_READ)
        }
    }

    override suspend fun importSettings(): String {
        val text = pendingImport ?: return NO_FILE
        pendingImport = null
        return try {
            val r = inner.mergeImport(text, openName(), others())
            // the open provider's library and the settings are saved through onSave; the others here
            storage.saveApp(SETTINGS_KEY, r.settings.decodeToString())
            for (lib in r.libraries) {
                val p = saved.list.firstOrNull { it.name == lib.name && it.id != current } ?: continue
                storage.saveText(p.id, TextKey.LIBRARY, lib.library.decodeToString())
            }
            IMPORTED
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            NOT_READ
        }
    }

    // ------------------------------------------------------------------ posters, pictures

    override fun wantPoster(id: Id) = posters.want(id)

    override fun leftOff(key: PosKey): String? = frames.address(key)

    /** Waits for the poster look-ups asked so far (tests). */
    suspend fun postersIdle() = posters.idle()

    /** Which services were asked, in order, for which title and when (tests). */
    val posterQuestions: List<Triple<String, Id, Long>> get() = synchronized(posters.asked) { posters.asked.toList() }

    // ------------------------------------------------------------------ playing

    override suspend fun loadEpisodes(seriesId: Id) {
        if (synchronized(episodesRead) { seriesId in episodesRead }) return
        val url = loginLock.withLock { inner.episodesRequest(seriesId) }
        val text = network.getText(url, EPISODES_MS)
        inner.readEpisodes(seriesId, text)
        synchronized(episodesRead) { episodesRead += seriesId }
    }

    private suspend fun prefs() {
        val all = runCatching { inner.settings() }.getOrDefault(emptyList())
        fun v(k: String) = all.firstOrNull { it.key == k }?.value
        trackPreferences(TrackPreferences(v(SettingKeys.AUDIO), v(SettingKeys.SUBS)))
    }

    override suspend fun play(request: PlayRequest): PlayInfo {
        if (!network.online()) throw IllegalStateException("No internet. Playback needs a connection.")
        prefs()
        return when (request.kind) {
            PlayKind.LIVE -> {
                val ch = inner.channel(request.id)
                val v = request.version.coerceIn(0, (ch.versions.size - 1).coerceAtLeast(0))
                val url = loginLock.withLock { inner.liveUrl(ch.id, v) }
                val cat = request.category
                val shelf = inner.shelfOf(ch.id)
                PlayInfo(
                    request = request.copy(version = v), url = url, start = 0.0,
                    kicker = PlayerWords.liveKicker(ch.num, shelf, ch.versions.getOrNull(v)?.label),
                    title = ch.name, videoTitle = ch.name, colour = ch.colour,
                    versions = ch.versions.map { it.label }, version = v, key = null, titleId = ch.id,
                    channel = ch, category = cat, shelf = shelf,
                )
            }
            PlayKind.MOVIE -> {
                val d = inner.detail(request.id)
                val v = request.version.coerceIn(0, (d.copies.size - 1).coerceAtLeast(0))
                val url = loginLock.withLock { inner.movieUrl(request.id, v) }
                PlayInfo(
                    request = request.copy(version = v), url = url, start = inner.startPosition(request.id),
                    kicker = d.meta, title = d.title, videoTitle = d.title, colour = d.colour,
                    versions = d.copies.map { it.label }, version = v, key = request.id, titleId = request.id,
                )
            }
            PlayKind.EPISODE -> {
                val parts = request.id.split(':')
                val series = parts[0]
                val season = parts.getOrNull(1)?.toIntOrNull() ?: 1
                val ep = parts.getOrNull(2)?.toIntOrNull() ?: 1
                loadEpisodes(series)
                val d = inner.detail(series, season)
                val row = d.episodes.firstOrNull { it.key == request.id }
                val url = loginLock.withLock { inner.episodeUrl(request.id) }
                PlayInfo(
                    request = request, url = url, start = inner.startPosition(request.id),
                    kicker = "${d.title} · Season $season · Episode $ep", title = PlayerWords.episodeTitle(ep), videoTitle = d.title,
                    colour = d.colour, versions = emptyList(), version = 0, key = request.id, titleId = series,
                    seriesId = series, season = season, episode = ep,
                )
            }
        }
    }

    override suspend fun keepFrame(key: PosKey) {
        // a title watched to the end leaves Continue watching: its picture goes with it
        val p = runCatching { inner.progress(key) }.getOrNull()
        if (p == null || p.finished) {
            frames.remove(key)
            return
        }
        val jpeg = runCatching { player.grabFrame(480) }.getOrNull() ?: return
        frames.save(key, jpeg)
    }

    override suspend fun keepPosterFrame(titleId: Id) {
        val d = runCatching { inner.detail(titleId) }.getOrNull() ?: return
        if (d.poster.isNotEmpty() || posters.has(titleId)) return
        val jpeg = runCatching { player.grabFrame(480) }.getOrNull() ?: return
        val address = posterFrames.save(titleId, jpeg) ?: return
        posters.keepFrame(titleId, address)
    }

    // ------------------------------------------------------------------ search

    private suspend fun loadRecent() {
        val text = runCatching { storage.loadApp(RECENT_KEY) }.getOrNull() ?: return
        val a = runCatching { Json.parseToJsonElement(text) as? JsonArray }.getOrNull() ?: return
        recentSearches.value = a.mapNotNull { (it as? JsonPrimitive)?.contentOrNull }.take(RECENT_MAX)
    }

    private fun saveRecent(list: List<String>) {
        recentSearches.value = list
        val text = buildJsonArray { list.forEach { add(JsonPrimitive(it)) } }.toString()
        writes.trySend { storage.saveApp(RECENT_KEY, text) }
    }

    override fun rememberSearch(query: String) {
        val q = query.trim()
        if (q.isEmpty()) return
        saveRecent((listOf(q) + recentSearches.value.filter { !it.equals(q, ignoreCase = true) }).take(RECENT_MAX))
    }

    override fun forgetSearches() = saveRecent(emptyList())

    companion object {
        /** A day: the catalogue is refreshed once it is this old. */
        const val DAILY = 24 * 3600L

        /** After a background refresh fails, wait this long before trying again. */
        const val RETRY_AFTER = 10 * 60L
        const val CHECK_MS = 20_000L
        const val LIST_MS = 180_000L

        /** How often the sync screen hears how much of the lists has come. */
        const val PROGRESS_MS = 400L
        const val EPISODES_MS = 30_000L
        const val RECENT_MAX = 8

        /** "Today 20:58" → "Last synced today at 20:58" (the core's `synced_line`). */
        fun syncedLine(label: String): String {
            val i = label.lastIndexOf(' ')
            if (i < 0) return "Last synced $label"
            var day = label.substring(0, i)
            if (day == "Today" || day == "Yesterday") day = day.lowercase()
            return "Last synced $day at ${label.substring(i + 1)}"
        }
    }
}
