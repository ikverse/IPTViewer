package app.iptviewer

import app.iptviewer.core.ListActions
import app.iptviewer.core.Lists
import app.iptviewer.core.Login
import app.iptviewer.core.RustBrain
import app.iptviewer.core.SettingKeys
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.FakeLoginStore
import app.iptviewer.core.platform.FakeNetwork
import app.iptviewer.core.platform.FakeSettingsFile
import app.iptviewer.core.platform.FileStorage
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.PlatformException
import app.iptviewer.core.platform.SendAnswer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.player.FakePlayer
import app.iptviewer.player.TrackPreferences
import app.iptviewer.services.Details
import app.iptviewer.services.MSG_NO_LISTS
import app.iptviewer.services.MSG_REFRESHED
import app.iptviewer.services.MSG_REFRESH_FAILED
import app.iptviewer.services.MSG_REFUSED_FALLBACK
import app.iptviewer.services.RefreshState
import app.iptviewer.services.MSG_UNREACHABLE
import app.iptviewer.services.Notice
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.services.ProviderForm
import app.iptviewer.services.RealServices
import app.iptviewer.services.SyncState
import app.iptviewer.services.Titles
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The real Services (RealServices) on the real brain built for this PC, a FakeNetwork answering
 * with the recorded made-up answers in core/tests/fixtures, files in a temporary folder, the
 * in-memory login store and FakePlayer. Every login, address and title here is made up.
 */
class ServicesTest {
    companion object {
        private val HOME = Login("line.example.test:8080", "tester", "made-up-pw")
        private val FLAT = Login("other.example.test", "flatuser", "made-up-pw-2")
        private val REFUSED = Login("line.example.test:8080", "nobody", "made-up-wrong")
        private val ENDED = Login("line.example.test:8080", "ended", "made-up-ended")
        private val UNREACHABLE = Login("down.example.test", "tester", "made-up-pw")

        private fun fixture(name: String): String =
            File(System.getProperty("iptviewer.fixtures") ?: "../../core/tests/fixtures", name).readText()

        private const val ENDED_ACCOUNT = """{"user_info":{"username":"ended","auth":1,"status":"Expired","exp_date":"1600000000"},"server_info":{"timezone":"UTC"}}"""
    }

    private lateinit var root: File
    private val network = FakeNetwork()
    private val logins = FakeLoginStore()
    private val scopes = mutableListOf<CoroutineScope>()
    private val brains = mutableListOf<RustBrain>()
    private val prefs = mutableListOf<TrackPreferences>()

    /** The recorded answers, under the addresses the brain asks for each made-up login. */
    private fun answer(login: Login, account: String = fixture("account.json")) = runBlocking {
        val b = RustBrain.create()
        try {
            b.setLogin(login)
            val r = b.requests()
            network.answers[r.account] = account
            for (l in r.lists) {
                val text = fixture("${l.action}.json")
                network.answers[l.url] = text
                b.readList(l.action, text)
            }
            b.buildCatalogue(nowSeconds())
            for (t in b.titles(Lists.SERIES, emptyMap(), 0, 100).items) network.answers[b.episodesRequest(t.id)] = fixture("series_info.json")
        } finally {
            b.close()
        }
    }

    /** A new app over the same files and logins: a fresh start (as after the app was ended). */
    private fun app(player: FakePlayer = FakePlayer(), net: Network = network, restMs: Long = 3_000, titles: Titles? = null, againMs: Long = 2_000): RealServices {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        scopes += scope
        val brain = RustBrain.create()
        brains += brain
        return RealServices(
            brain = brain, player = player, network = net, storage = FileStorage(root), logins = logins,
            filesRoot = root, scope = scope, trackPreferences = { synchronized(prefs) { prefs += it } }, background = false,
            refreshRestMs = restMs, titles = titles, againMs = againMs,
        )
    }

    private suspend fun signInAndSync(s: RealServices, name: String, l: Login) {
        assertNull(s.saveProvider(ProviderForm(null, name, l.server, l.username, l.password)))
        val states = s.sync(refresh = false).toList()
        assertEquals(SyncState.Done, states.last())
    }

    @Before
    fun setUp() {
        root = Files.createTempDirectory("iptviewer-services").toFile()
        answer(HOME)
        answer(FLAT)
        answer(REFUSED, fixture("account_refused.json"))
        answer(ENDED, ENDED_ACCOUNT)
    }

    @After
    fun tearDown() {
        scopes.forEach { it.cancel() }
        brains.forEach { it.close() }
        root.deleteRecursively()
        extraRoots.forEach { it.deleteRecursively() }
    }

    /** No file the app wrote holds a password (logins are only in the login store). */
    private fun assertNoPasswordOnDisk() {
        for (f in root.walkTopDown().filter { it.isFile }) {
            val text = f.readBytes().decodeToString()
            for (p in listOf(HOME.password, FLAT.password)) assertFalse("${f.name} holds a password", text.contains(p))
        }
    }

    @Test
    fun signInAndFirstSync() = runBlocking {
        val s = app()
        assertEquals(Route.SignIn(), s.start())

        // refused, unreachable and missing words: nothing is kept
        val refused = s.saveProvider(ProviderForm(null, "", REFUSED.server, REFUSED.username, REFUSED.password))
        assertTrue("refused: $refused", !refused.isNullOrEmpty() && (refused == MSG_REFUSED_FALLBACK || refused.isNotBlank()))
        assertEquals(MSG_UNREACHABLE, s.saveProvider(ProviderForm(null, "", UNREACHABLE.server, UNREACHABLE.username, UNREACHABLE.password)))
        assertEquals("Enter the password.", s.saveProvider(ProviderForm(null, "", HOME.server, HOME.username, "")))
        assertTrue(s.providers.value.isEmpty())

        // an ended account: nothing kept, the Expired screen with the provider's sentence
        val notice = async { withTimeout(5_000) { s.notices.first() } }
        kotlinx.coroutines.yield()
        assertEquals("", s.saveProvider(ProviderForm(null, "", ENDED.server, ENDED.username, ENDED.password)))
        assertEquals(Notice.Expired, notice.await())
        assertTrue(s.providers.value.isEmpty())
        assertTrue(s.expiredText().isNotEmpty())

        // accepted: kept, open, and the first sync counts every list
        assertNull(s.saveProvider(ProviderForm(null, "Home", HOME.server, HOME.username, HOME.password)))
        val p = s.providers.value.single()
        assertEquals("Home", p.name)
        assertEquals("tester", p.username)
        assertEquals(1, p.tone)
        assertEquals("Home", s.openProvider.value?.name)
        val states = s.sync(refresh = false).toList()
        assertEquals(SyncState.Done, states.last())
        val last = states.filterIsInstance<SyncState.Running>().last().steps
        assertEquals(listOf("Channels", "Movies", "Series", "Reading names and tags"), last.map { it.label })
        assertTrue(last.take(3).all { it.total > 0 && it.done == it.total })
        assertTrue(s.providers.value.single().synced.startsWith("Last synced today at"))
        assertTrue(s.settingsInfo().synced.contains("channels"))
        s.flush()
        assertNotNull(FileStorage(root).loadCatalogue("p1"))
        assertNoPasswordOnDisk()
    }

    /**
     * A made-up IPTViewer account service (Firebase's sign-in and documents), answering through
     * the stand-in network. Never the real one.
     */
    private class FakeFirebase {
        val users = HashMap<String, Pair<String, String>>()
        val docs = HashMap<String, Pair<String, String>>()
        private var clock = 0

        @Synchronized
        fun answer(method: String, url: String, body: String, headers: Map<String, String>): SendAnswer {
            val route = url.substringBefore('?')
            fun ok(v: JsonObject) = SendAnswer(200, v.toString())
            fun err(status: Int, m: String) = SendAnswer(status, buildJsonObject { put("error", buildJsonObject { put("message", m) }) }.toString())
            if (route.endsWith("/accounts:signUp") || route.endsWith("/accounts:signInWithPassword")) {
                val v = Json.parseToJsonElement(body).jsonObject
                val email = v["email"]!!.jsonPrimitive.content
                val pass = v["password"]!!.jsonPrimitive.content
                val uid = if (route.endsWith("signUp")) {
                    if (email in users) return err(400, "EMAIL_EXISTS")
                    "uid${users.size + 1}".also { users[email] = it to pass }
                } else {
                    val u = users[email]?.takeIf { it.second == pass } ?: return err(400, "INVALID_LOGIN_CREDENTIALS")
                    u.first
                }
                return ok(buildJsonObject { put("localId", uid); put("email", email); put("idToken", "idt-$uid"); put("refreshToken", "rt-$uid-long"); put("expiresIn", "3600") })
            }
            if (route.endsWith("/v1/token")) {
                val uid = body.substringAfter("refresh_token=", "").removePrefix("rt-").removeSuffix("-long")
                if (uid.isEmpty()) return err(400, "INVALID_REFRESH_TOKEN")
                return ok(buildJsonObject { put("user_id", uid); put("id_token", "idt-$uid"); put("refresh_token", "rt-$uid-long"); put("expires_in", "3600") })
            }
            val rest = route.substringAfter("/documents/users/", "")
            if (rest.isEmpty()) return err(404, "NOT_FOUND")
            val uid = rest.substringBefore("/sync/")
            // only the account's own documents, with its own pass
            if (headers["Authorization"] != "Bearer idt-$uid") return err(403, "PERMISSION_DENIED")
            if (method == "GET") {
                val (text, at) = docs[rest] ?: return err(404, "NOT_FOUND")
                return ok(buildJsonObject { put("fields", buildJsonObject { put("data", buildJsonObject { put("stringValue", text) }) }); put("updateTime", at) })
            }
            val text = Json.parseToJsonElement(body).jsonObject["fields"]!!.jsonObject["data"]!!.jsonObject["stringValue"]!!.jsonPrimitive.content
            clock++
            val at = "2026-12-19T10:00:%02dZ".format(clock)
            docs[rest] = text to at
            return ok(buildJsonObject { put("updateTime", at) })
        }
    }

    /** A second phone: its own files and logins, the same network (and so the same account service). */
    private fun otherPhone(): RealServices {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        scopes += scope
        val brain = RustBrain.create()
        brains += brain
        val r = Files.createTempDirectory("iptviewer-services-b").toFile()
        extraRoots += r
        return RealServices(
            brain = brain, player = FakePlayer(), network = network, storage = FileStorage(r), logins = FakeLoginStore(),
            filesRoot = r, scope = scope, background = false,
        )
    }

    private val extraRoots = mutableListOf<File>()

    @Test
    fun theAccountSyncsProvidersWithTheirPasswordsAndTheLists() = runBlocking {
        val firebase = FakeFirebase()
        network.server = firebase::answer

        // phone A: a provider, a title in My list, then the account is created
        val a = app()
        a.brain.accountEndpoints("http://firebase.example.test")
        a.start()
        signInAndSync(a, "Home", HOME)
        val series = a.brain.titles(Lists.SERIES, emptyMap(), 0, 10).items.first()
        a.brain.setInMyList(series.id, true, nowSeconds())
        assertNotNull(a.accountSignIn("viewer@example.test", "short", create = true))
        assertNull(a.accountSignIn("viewer@example.test", "long-enough-1", create = true))
        a.cloudIdle()
        assertEquals("viewer@example.test", a.settingsInfo().syncEmail)
        assertTrue(a.settingsInfo().syncLine, a.settingsInfo().syncLine.startsWith("Last synced"))
        val providers = firebase.docs.entries.first { it.key.endsWith("/sync/providers") }.value.first
        // the provider's password travels in the providers document (2026-12-20), nowhere else
        assertTrue(providers.contains("Home") && providers.contains(HOME.username) && providers.contains(HOME.server) && providers.contains(HOME.password))
        for ((_, url, body) in network.sent) {
            if (!url.substringBefore("?").endsWith("/sync/providers")) assertFalse(url, body.contains(HOME.password))
        }
        assertTrue(firebase.docs.keys.any { it.contains("/sync/p-") })

        // phone B, a first start: Sign in, then the account brings the provider, signed in
        val b = otherPhone()
        b.brain.accountEndpoints("http://firebase.example.test")
        assertEquals(Route.SignIn(), b.start())
        assertNull(b.accountSignIn("viewer@example.test", "long-enough-1", create = false))
        b.cloudIdle()
        val row = b.providers.value.single()
        assertEquals("Home", row.name)
        assertNotEquals("Enter password", row.status)
        assertEquals(HOME.server, row.address)
        assertEquals(HOME.username, row.username)
        assertEquals("opens with nothing to type", Route.Sync(), b.chooseProvider(row.id))
        assertEquals(SyncState.Done, b.sync(refresh = false).toList().last())
        b.cloudIdle()
        assertTrue("My list came from phone A", b.brain.myList().any { it.id == series.id })

        // signed out of sync: the lists stay
        b.accountSignOut()
        assertNull(b.settingsInfo().syncEmail)
        assertTrue(b.brain.myList().any { it.id == series.id })
    }

    @Test
    fun saveAndReloadAfterARestart() = runBlocking {
        val player = FakePlayer()
        val s = app(player)
        s.start()
        signInAndSync(s, "Home", HOME)
        val movie = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 10).items.first()
        val series = s.brain.titles(Lists.SERIES, emptyMap(), 0, 10).items.first()
        s.brain.setInMyList(series.id, true, nowSeconds())
        s.brain.setFavourite(s.brain.channels("All", emptyMap(), 0, 1).items.first().id, true, nowSeconds())
        s.brain.cycleSetting(SettingKeys.TEXT_SIZE)
        val size = s.brain.settings().first { it.key == SettingKeys.TEXT_SIZE }.value
        s.rememberSearch("pretend")
        s.rememberSearch("harbour")

        // playing a movie: the settings reach the player; the position and the left-off picture are kept
        val info = s.play(PlayRequest(PlayKind.MOVIE, movie.id))
        assertTrue(prefs.isNotEmpty())
        player.streams[info.url] = 5_000.0
        player.open(info.url, info.start)
        player.seekTo(1_200.0)
        s.brain.savePosition(movie.id, 1_200.0, 5_000.0, nowSeconds())
        s.keepFrame(movie.id)
        assertNotNull(s.leftOff(movie.id))
        player.stop()
        s.flush()

        // the app is ended and opened again: Home at once, everything still there
        val again = app()
        assertEquals(Route.Home, again.start())
        assertEquals("Home", again.openProvider.value?.name)
        assertEquals(listOf("harbour", "pretend"), again.recentSearches.value)
        assertEquals(size, again.brain.settings().first { it.key == SettingKeys.TEXT_SIZE }.value)
        assertTrue(again.brain.myList().any { it.id == series.id })
        assertEquals(1, again.brain.favouriteChannels().size)
        assertEquals(1_195.0, again.brain.startPosition(movie.id), 0.5)
        val frame = again.leftOff(movie.id)
        assertNotNull(frame)
        assertTrue(File(frame!!.removePrefix("file://")).isFile)

        // removing it from Continue watching takes its picture too
        again.brain.removeFromContinue(movie.id)
        assertNull(again.leftOff(movie.id))
        assertFalse(File(frame.removePrefix("file://")).exists())
        again.forgetSearches()
        again.flush()
        assertTrue(app().also { it.start() }.recentSearches.value.isEmpty())
        assertNoPasswordOnDisk()
    }

    @Test
    fun switchEditAndRemoveProviders() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        val id = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 1).items.first().id
        s.brain.setInMyList(id, true, nowSeconds())
        signInAndSync(s, "Holiday flat", FLAT)
        assertEquals(listOf("Home", "Holiday flat"), s.providers.value.map { it.name })
        assertEquals("Holiday flat", s.openProvider.value?.name)
        // each provider keeps its own My list
        assertTrue(s.brain.myList().isEmpty())
        assertEquals(Route.Home, s.chooseProvider("p1"))
        assertEquals("Home", s.openProvider.value?.name)
        assertTrue(s.brain.myList().any { it.id == id })

        // Edit: a new name alone; an empty password keeps the saved one
        assertNull(s.saveProvider(ProviderForm("p2", "Flat", FLAT.server, FLAT.username, "")))
        assertEquals("Flat", s.providers.value[1].name)
        assertEquals(FLAT, logins.load("p2"))

        // Remove: its login and files go; the other stays open
        s.flush()
        s.removeProvider("p2")
        assertEquals(listOf("Home"), s.providers.value.map { it.name })
        assertNull(logins.load("p2"))
        assertFalse(FileStorage(root).providers().contains("p2"))
        assertEquals("Home", s.openProvider.value?.name)

        // Sign out: the login goes, the lists stay
        s.signOut()
        assertNull(logins.load("p1"))
        assertEquals(Route.Providers, app().start())
        assertNotNull(FileStorage(root).loadCatalogue("p1"))
    }

    @Test
    fun postersAskedPolitelyInOrder() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        // titles the provider sends no picture for
        val bare = (s.brain.titles(Lists.SERIES, emptyMap(), 0, 100).items + s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items).filter { it.poster.isEmpty() }
        assertTrue("the fixtures have titles without a poster", bare.size >= 2)
        val series = bare.first { it.kind == app.iptviewer.core.TitleKind.SERIES }
        val look = s.brain.posterLookup(series.id)!!
        assertEquals("tvmaze", look.steps.first().service)
        // TVmaze knows nothing; Wikipedia has the article, and a picture from the allowed host
        network.answers[look.steps[0].url] = "[]"
        network.answers[look.steps[1].url] =
            """{"query":{"pages":[{"index":1,"title":"${series.title}","description":"television series","thumbnail":{"source":"https://upload.wikimedia.org/made-up.jpg"}}]}}"""
        for (t in bare) s.wantPoster(t.id)
        withTimeout(30_000) { s.postersIdle() }
        assertEquals("https://upload.wikimedia.org/made-up.jpg", s.foundPosters.value[series.id])
        val asked = s.posterQuestions
        // TVmaze before Wikipedia for the series
        assertEquals(listOf("tvmaze", "wikipedia-en"), asked.filter { it.second == series.id }.map { it.first })
        // at least half a second between two questions to one service
        for ((service, times) in asked.groupBy({ it.first }, { it.third })) {
            for (i in 1 until times.size) assertTrue("$service asked too soon", times[i] - times[i - 1] >= 490)
        }
        // every title without a picture was looked for (Arabic titles on the Arabic Wikipedia first)
        assertTrue(bare.all { t -> asked.any { it.second == t.id && it.first.startsWith("wikipedia") } })
        s.flush()

        // after a restart the found poster is on disk: no question asked
        val again = app()
        again.start()
        // (the refresh on opening starts the poster list afresh: ask once it is over)
        again.openingRefreshIdle()
        again.wantPoster(series.id)
        withTimeout(10_000) { again.postersIdle() }
        assertEquals("https://upload.wikimedia.org/made-up.jpg", again.foundPosters.value[series.id])
        assertTrue(again.posterQuestions.isEmpty())
    }

    @Test
    fun exportAndImportSettings() = runBlocking {
        val s = app()
        val file = FakeSettingsFile()
        s.settingsFile = file
        s.start()
        signInAndSync(s, "Home", HOME)
        val id = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 1).items.first().id
        s.brain.setInMyList(id, true, nowSeconds())
        assertEquals("Settings saved to IPTViewer-settings.json", s.exportSettings())
        val text = file.saved!!
        assertFalse(text.contains(HOME.password))
        assertFalse(text.contains(HOME.server))

        s.brain.setInMyList(id, false, nowSeconds())
        file.toImport = text
        val offer = s.previewImport()
        assertNull(offer.message)
        assertTrue(offer.lines.isNotEmpty())
        // the second press uses the file read by the first: the picker is not shown again
        file.toImport = null
        assertEquals("Settings imported", s.importSettings())
        assertTrue(s.brain.myList().any { it.id == id })

        file.toImport = "not a settings file"
        assertNotNull(s.previewImport().message)
        file.cancel = true
        assertEquals("No file was chosen", s.previewImport().message)
    }

    @Test
    fun offlineKeepsTheSavedCatalogue() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        network.setOnline(false)
        assertFalse(s.online.value)
        assertTrue(s.offlineLine().startsWith("No internet · showing the catalogue saved today at "))
        val again = app()
        assertEquals(Route.Home, again.start())
        assertTrue(again.brain.home(20513).rows.isNotEmpty())
        // a refresh without a connection keeps the catalogue
        val end = again.sync(refresh = true).toList().last()
        assertTrue(end is SyncState.Failed)
        assertNotNull(again.brain.summary())
        network.setOnline(true)
    }

    // ------------------------------------------------------------------ the background refresh

    /** How many times the channel list was asked for: one per refresh or sync. */
    private fun syncs() = network.asked.count { it.contains("get_live_streams") }

    /** Every notice the app sends from now on. */
    private fun heard(s: RealServices): MutableList<Notice> {
        val said = java.util.concurrent.CopyOnWriteArrayList<Notice>()
        scopes.first().launch(start = CoroutineStart.UNDISPATCHED) { s.notices.collect { said += it } }
        return said
    }

    private suspend fun until(what: String, ms: Long = 10_000, ok: () -> Boolean) {
        withTimeout(ms) { while (!ok()) delay(10) }
        assertTrue(what, ok())
    }

    @Test
    fun refreshOnOpeningOncePerProviderPerStart() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        signInAndSync(s, "Holiday flat", FLAT)
        // signing in and the first sync count as this start's refresh: opening again asks nothing
        val first = syncs()
        assertEquals(Route.Home, s.chooseProvider("p1"))
        assertEquals(Route.Home, s.chooseProvider("p2"))
        s.openingRefreshIdle()
        assertEquals(first, syncs())
        s.flush()

        // a new start: the provider it opens on is refreshed once, in the background, on Home
        val again = app(restMs = 100)
        val said = heard(again)
        val before = syncs()
        assertEquals(Route.Home, again.start())
        again.openingRefreshIdle()
        assertEquals(before + 1, syncs())
        // opening it again, or going back to it, does not refresh it again
        assertEquals(Route.Home, again.chooseProvider("p2"))
        again.openingRefreshIdle()
        assertEquals(before + 1, syncs())
        // the other provider, opened for the first time since the start: refreshed once
        assertEquals(Route.Home, again.chooseProvider("p1"))
        again.openingRefreshIdle()
        assertEquals(before + 2, syncs())
        assertEquals(Route.Home, again.chooseProvider("p2"))
        assertEquals(Route.Home, again.chooseProvider("p1"))
        again.openingRefreshIdle()
        assertEquals(before + 2, syncs())
        // the app's own refreshes turn the button, then a tick, with no toast
        until("the button rests") { again.refreshState.value == RefreshState.IDLE }
        assertEquals(listOf(RefreshState.BUSY, RefreshState.OK, RefreshState.BUSY, RefreshState.OK), again.refreshButton.seen.filter { it != RefreshState.IDLE })
        assertTrue(said.none { it is Notice.Say })
        again.flush()

        // the next start refreshes again
        val third = app()
        assertEquals(Route.Home, third.start())
        third.openingRefreshIdle()
        assertEquals(before + 3, syncs())
    }

    @Test
    fun theListsComeAtTheSameTime() = runBlocking {
        // the series list answers only once the other five have been asked for: one after
        // another, the sync would wait on it for ever
        val others = ListActions.ALL - ListActions.SERIES
        val askedFor = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
        val allAsked = CompletableDeferred<Unit>()
        val slowSeries = object : Network by network {
            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String =
                getText(url, timeoutMs, headers) { }

            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String {
                val action = ListActions.ALL.firstOrNull { Regex("action=$it(&|$)").containsMatchIn(url) }
                if (action != null && action != ListActions.SERIES) {
                    askedFor += action
                    if (askedFor.containsAll(others)) allAsked.complete(Unit)
                }
                if (action == ListActions.SERIES) {
                    allAsked.await()
                    onBytes(3L * 1024 * 1024)
                    delay(600)
                }
                return network.getText(url, timeoutMs, headers)
            }
        }
        // first, one list failing ends the first sync with the lists' words
        val failing = app(net = object : Network by network {
            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String =
                getText(url, timeoutMs, headers) { }

            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String {
                if (Regex("action=get_vod_streams(&|$)").containsMatchIn(url)) throw PlatformException(PlatformException.Kind.HTTP, "The server answered 500.", 500)
                return network.getText(url, timeoutMs, headers)
            }
        })
        failing.start()
        assertNull(failing.saveProvider(ProviderForm(null, "Home", HOME.server, HOME.username, HOME.password)))
        assertEquals(SyncState.Failed(MSG_NO_LISTS), withTimeout(20_000) { failing.sync(refresh = false).toList() }.last())
        failing.flush()

        // then the same provider, opened again, its series list slow
        val s = app(net = slowSeries)
        assertEquals(Route.Sync(), s.start())
        val states = withTimeout(20_000) { s.sync(refresh = false).toList() }
        assertEquals(SyncState.Done, states.last())
        val running = states.filterIsInstance<SyncState.Running>().map { it.steps }
        // while the series came, the channels and movies were already counted and the series row said how much had come
        assertTrue(running.any { it[0].done > 0 && it[1].done > 0 && it[2].done == 0 && it[2].bytes == 3L * 1024 * 1024 })
        // reading names and tags waits for every list
        assertTrue(running.filter { it[2].done == 0 }.all { it[3].waiting })
        assertTrue(running.last().take(3).all { it.total > 0 && it.done == it.total })
    }

    @Test
    fun backgroundRefreshKeepsTheCatalogue() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        s.flush()

        // the movie list is held back: the refresh on opening waits on it
        val gate = CompletableDeferred<Unit>()
        val held = object : Network by network {
            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String {
                if (url.contains("get_vod_streams")) gate.await()
                return network.getText(url, timeoutMs, headers)
            }

            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String =
                getText(url, timeoutMs, headers)
        }
        val again = app(net = held, restMs = 200)
        val said = heard(again)
        val vod = { network.asked.count { it.contains("get_vod_streams") } }
        val vodBefore = vod()
        assertEquals(Route.Home, again.start())
        until("the refresh is under way") { again.refreshState.value == RefreshState.BUSY }
        // meanwhile everything stays browsable on the saved catalogue
        assertTrue(again.brain.home(20513).rows.isNotEmpty())
        assertTrue(again.brain.titles(Lists.MOVIES, emptyMap(), 0, 10).items.isNotEmpty())
        assertNotNull(again.brain.summary())
        // pressing the button meanwhile starts nothing more: the running refresh is the one asked for
        again.refresh()
        gate.complete(Unit)
        again.openingRefreshIdle()
        delay(100)
        assertEquals(vodBefore + 1, vod())
        assertEquals(RefreshState.OK, again.refreshState.value)
        assertTrue(said.none { it is Notice.Say })

        // asked for and failing: the warning sign and the toast; the saved catalogue stays
        until("the button rests") { again.refreshState.value == RefreshState.IDLE }
        val failing = network.answers.keys.first { Regex("action=get_series(&|$)").containsMatchIn(it) && it.contains("tester") }
        network.failures[failing] = PlatformException(PlatformException.Kind.HTTP, "The server answered 500.", 500)
        val rows = again.brain.home(20513).rows.size
        again.refresh()
        until("the refresh failed") { said.any { it is Notice.Say } }
        assertEquals(Notice.Say(MSG_REFRESH_FAILED), said.last { it is Notice.Say })
        assertEquals(RefreshState.FAILED, again.refreshState.value)
        assertNotNull(again.brain.summary())
        assertEquals(rows, again.brain.home(20513).rows.size)
        until("the warning sign goes") { again.refreshState.value == RefreshState.IDLE }

        // asked for and working: the tick and "Catalogue updated"
        network.failures.clear()
        said.clear()
        again.refresh()
        until("the refresh ended") { said.any { it is Notice.Say } }
        assertEquals(Notice.Say(MSG_REFRESHED), said.first { it is Notice.Say })
        // (the same lists: nothing tells the screens to read them again)
        assertFalse(said.contains(Notice.CatalogueChanged))
        assertEquals(RefreshState.OK, again.refreshState.value)
        until("the tick goes") { again.refreshState.value == RefreshState.IDLE }
        val seen = again.refreshButton.seen.toList()
        assertEquals(
            listOf(RefreshState.BUSY, RefreshState.OK, RefreshState.IDLE, RefreshState.BUSY, RefreshState.FAILED, RefreshState.IDLE, RefreshState.BUSY, RefreshState.OK, RefreshState.IDLE),
            seen,
        )
    }

    // ------------------------------------------------- a refresh under the open screens

    /** The provider's movie list for HOME from now on, with a new film above the others. */
    private fun addFilmAbove() {
        val url = network.answers.keys.first { it.contains("get_vod_streams") && it.contains("tester") }
        val film = """{"num":0,"name":"A Brand New Film (2026)","stream_id":"9901","stream_icon":"","rating":"6","added":"1700000000","category_id":"20","container_extension":"mkv"}"""
        network.answers[url] = "[" + film + "," + network.answers[url]!!.trim().removePrefix("[")
    }

    /** The app's screens over [s]. */
    private fun screens(s: RealServices, vararg routes: Route): AppState = AppState(s, Navigator(routes.toList()), scopes.last())

    private suspend fun refreshed(s: RealServices, said: MutableList<Notice>) {
        said.clear()
        s.refresh()
        until("the refresh ended") { said.any { it is Notice.Say } }
        assertEquals(Notice.Say(MSG_REFRESHED), said.first { it is Notice.Say })
    }

    @Test
    fun aRefreshKeepsPagesOnTheirTitles() = runBlocking {
        val s = app()
        s.start()
        signInAndSync(s, "Home", HOME)
        val said = heard(s)
        val movies = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items
        val film = movies.last()
        val app = screens(s, Route.Movies, Route.Detail(film.id))
        val key = app.pageKey(app.nav.current)
        app.focused = "grid|" + film.id

        // the same lists: they stay, Home and the title pages load again
        refreshed(s, said)
        assertEquals(0, app.lists)
        assertEquals(1, app.refreshes)
        assertEquals(Route.Detail(film.id), app.nav.current)

        // a film added above it: every id moves, the page and the focus stay on the title
        addFilmAbove()
        refreshed(s, said)
        assertEquals(1, app.lists)
        assertEquals(2, app.refreshes)
        val now = (app.nav.current as Route.Detail).id
        assertNotEquals(film.id, now)
        assertEquals(film.title, s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items.first { it.id == now }.title)
        assertEquals("the page keeps its place", key, app.pageKey(app.nav.current))
        assertEquals("grid|$now", app.refocus)

        // the film is gone: back in the list
        val url = network.answers.keys.first { it.contains("get_vod_streams") && it.contains("tester") }
        network.answers[url] = "[" + network.answers[url]!!.substring(1, network.answers[url]!!.indexOf('}') + 1) + "]"
        refreshed(s, said)
        assertEquals(Route.Movies, app.nav.current)
        assertNull(app.refocus)
    }

    @Test
    fun aRefreshWaitsForThePlayer() = runBlocking {
        val s = app(againMs = 100)
        s.start()
        signInAndSync(s, "Home", HOME)
        val said = heard(s)
        val film = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items.last()
        val app = screens(s, Route.Movies, Route.Detail(film.id))
        addFilmAbove()
        app.play(PlayRequest(PlayKind.MOVIE, film.id))
        assertTrue(app.playing)
        s.refresh()
        delay(500)
        // what plays keeps its id, nothing was replaced and nothing is said
        assertEquals(0, app.refreshes)
        assertEquals(film.title, s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items.first { it.id == film.id }.title)
        assertTrue(said.none { it is Notice.Say })
        // once it is left, the refresh asked for runs
        app.nav.back()
        until("the refresh ran again") { said.any { it is Notice.Say } }
        assertEquals(1, app.lists)
        assertNotEquals(Route.Detail(film.id), app.nav.current)
    }

    @Test
    fun aTitleOpenedDuringTheSwapOpensAtItsNewId() = runBlocking {
        val app = AppState(app(), Navigator(listOf(Route.Movies)), scopes.last())
        app.replaceLists {
            app.openId("m0")
            assertEquals(Route.Movies, app.nav.current);
            { ids -> ids.map { if (it == "m0") "m1" else null } }
        }
        until("the page opened") { app.nav.current is Route.Detail }
        assertEquals(Route.Detail("m1"), app.nav.current)
    }

    @Test
    fun loadingBarsOnlyWithoutASavedCatalogue() = runBlocking {
        val s = app()
        assertEquals(Route.SignIn(), s.start())
        signInAndSync(s, "Home", HOME)
        // a second provider signed in but never synced: the loading bars; the first: Home
        assertNull(s.saveProvider(ProviderForm(null, "Holiday flat", FLAT.server, FLAT.username, FLAT.password)))
        assertEquals(Route.Home, s.chooseProvider("p1"))
        assertEquals(Route.Sync(), s.chooseProvider("p2"))
        s.flush()

        // after a restart: still the loading bars for the one with nothing saved, Home for the other
        val again = app()
        assertEquals(Route.Sync(), again.start())
        again.openingRefreshIdle()
        assertEquals(RefreshState.IDLE, again.refreshState.value)
        assertEquals(Route.Home, again.chooseProvider("p1"))
        again.openingRefreshIdle()
        // a refresh never takes the catalogue away, so Home stays Home
        assertNotNull(again.brain.summary())
        assertEquals(Route.Home, again.chooseProvider("p1"))
    }

    /**
     * Live TV › Matches: after the first sync beIN's channel list is asked for and kept as an app
     * value; nothing is asked while a stream plays or with Settings › Matches off.
     */
    @Test
    fun matchesDownloadsInTheBackground() = runBlocking {
        val bein = "https://www.beinsports.com/api/opta/tv-channel?region=en-mena"
        network.answers[bein] = fixture("bein_tv_channel.json")
        // one storage, opened before the app starts: a new one clears away files still being saved
        val disk = FileStorage(root)
        assertNull(disk.loadApp("matches"))
        val player = FakePlayer()
        val s = app(player)
        s.start()
        signInAndSync(s, "Home", HOME)
        withTimeout(5_000) { while (bein !in network.asked) delay(20) }
        // asked for first, saved a moment later
        withTimeout(5_000) { while (disk.loadApp("matches") == null) delay(20) }
        s.flush()
        assertTrue(disk.loadApp("matches")!!.contains("beIN SPORTS 1"))
        // the made-up provider has no beIN channel: no schedule to ask for
        assertFalse(s.matchesTick(force = true))
        assertFalse(network.asked.any { it.contains("tv-event") })
        // off: nothing at all
        val before = network.asked.size
        assertEquals("Off", s.brain.cycleSetting(SettingKeys.MATCHES))
        assertFalse(s.matchesTick(force = true))
        assertEquals(before, network.asked.size)
        assertEquals("On", s.brain.cycleSetting(SettingKeys.MATCHES))
        // the Matches view is there, waiting for a schedule
        assertEquals("loading", s.brain.matchesView("All", nowSeconds(), 7).state)
    }

    /** Missing details and IMDb ratings (a made-up title database, and made-up answers for the film
     *  that is newer than it): there at once, and for every provider. */
    @Test
    fun missingDetailsComeWhileTheAppIsOpen() = runBlocking {
        fun gz(text: String) = java.io.ByteArrayOutputStream().also { o -> java.util.zip.GZIPOutputStream(o).use { it.write(text.toByteArray()) } }.toByteArray()
        val wikidata = gz("IPTViewer details file 1\nanotherpretendmovie\tm\t7\t7\t\tJapan\t\t\nend\t1\n")
        val ratings = gz("tconst\taverageRating\tnumVotes\ntt0000007\t8.8\t2100000\ntt0000008\t7.1\t30000\n")
        val sum = "%08x".format(java.util.zip.CRC32().also { it.update(wikidata) }.value)
        val asked = mutableListOf<String>()
        var cut = true
        val titles: Titles = { name ->
            asked += name
            when (name) {
                "files.json" -> """{"wikidata":{"sum":"$sum","made":"2001-01-01"}}""".toByteArray()
                else -> if (cut) wikidata.copyOf(30) else wikidata
            }.inputStream()
        }
        fun row(f: String, p: String, v: String) = """{"f":{"value":"http://www.wikidata.org/entity/$f"},"p":{"value":"$p"},"vs":{"value":"$v"}}"""
        val answer = listOf(
            row("Q9", "name", "The Made Up Film"), row("Q9", "imdb", "tt0000008"), row("Q9", "kind", "Q1"), row("Q9", "country", "Q2"),
            row("Q1", "label", "film"), row("Q2", "label", "Egypt"),
        )
        val net = object : Network by network {
            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String =
                if (url.startsWith("https://api.tvmaze.com/")) "[]".also { asked += "tvmaze.com" } else network.getText(url, timeoutMs, headers)
            override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String = network.getText(url, timeoutMs, headers, onBytes)
            override suspend fun getBytes(url: String, timeoutMs: Long, headers: Map<String, String>): ByteArray =
                if (url.startsWith("https://datasets.imdbws.com/")) ratings.also { asked += "ratings" } else network.getBytes(url, timeoutMs, headers)
            override suspend fun send(method: String, url: String, body: String, timeoutMs: Long, headers: Map<String, String>): SendAnswer {
                if (!url.startsWith("https://query.wikidata.org/")) return network.send(method, url, body, timeoutMs, headers)
                asked += "wikidata.org"
                assertTrue("The+Made+Up+Film" in body && "Pretend" !in body)
                return SendAnswer(200, """{"results":{"bindings":[${answer.joinToString(",")}]}}""")
            }
        }
        suspend fun countries(s: RealServices) = s.brain.filterValues(Lists.MOVIES, "Country", emptyMap()).map { it.label }
        suspend fun badges(s: RealServices) = s.brain.titles(Lists.MOVIES, emptyMap(), 0, 100).items.filter { it.imdb.isNotEmpty() }.map { it.imdb to it.votes }

        val s = app(net = net, titles = titles)
        s.start()
        signInAndSync(s, "Home", HOME)
        network.setOnline(false)
        assertEquals("nothing is looked up with no connection", Details.Turn.NOTHING, s.detailsTurn())
        network.setOnline(true)
        assertEquals("a file cut short is not used", Details.Turn.FAILED, s.detailsTurn())
        assertEquals(listOf("Couldn't download", "Couldn't download"), s.settingsInfo().details)
        cut = false
        asked.clear()
        assertEquals(Details.Turn.READ, s.detailsTurn())
        assertEquals(listOf("wikidata", "wikidata.org", "ratings"), asked.filter { it != "tvmaze.com" })
        val both = setOf("8.8" to "2.1M", "7.1" to "30K")
        assertEquals("the badges show at once", both, badges(s).toSet())
        assertFalse("the open lists stay as they are", "Japan" in countries(s))
        s.brain.detailsFill()
        assertTrue("then filled in", countries(s).containsAll(listOf("Japan", "Egypt")))
        assertTrue(s.settingsInfo().details.all { Regex("[2-9] of .*").matches(it) })
        assertEquals("nothing is due", Details.Turn.NOTHING, s.detailsTurn())

        // another provider with the same titles: nothing is asked or downloaded for what is known
        asked.clear()
        signInAndSync(s, "Flat", FLAT)
        assertEquals("known for every provider", both, badges(s).toSet())
        s.detailsTurn()
        assertTrue("nothing is asked or downloaded: $asked", asked.none { ".com" in it || ".org" in it || it == "ratings" })
        s.flush()

        val again = app(net = net, titles = titles)
        again.start()
        assertTrue("there at the next start", "Japan" in countries(again))
        assertEquals(both, badges(again).toSet())
    }
}
