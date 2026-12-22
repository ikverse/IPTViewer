package app.iptviewer.core

import java.io.File
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.junit.AfterClass
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.BeforeClass
import org.junit.Test

/**
 * The real brain over JNI, loaded from the library built for this PC (`:core:rustHost`), on
 * the made-up lists in `core/tests/fixtures`: a build-and-browse round trip, the same walk as
 * samsung/core-wasm/tests/brain.mjs. The shared search cases (shared/search-cases.json) need
 * the private provider lists in sample/, so they are not run here.
 *
 * The login is made up; nothing here is a real provider.
 */
class RustBrainTest {
    companion object {
        private val LOGIN = Login("line.example.test:8080", "tester", "made-up-pw")
        private const val NOW = 1_797_109_440L // Sat 12 Dec 2026 21:04 UTC
        private const val TZ = 7200L

        private lateinit var brain: RustBrain
        private val saves = mutableListOf<SaveEvent>()
        private lateinit var summary: CatalogueSummary
        private lateinit var catalogue: ByteArray

        private fun fixture(name: String): String =
            File(System.getProperty("iptviewer.fixtures") ?: "../../core/tests/fixtures", name).readText()

        @BeforeClass
        @JvmStatic
        fun build() = runBlocking<Unit> {
            brain = RustBrain.create()
            brain.onSave { synchronized(saves) { saves += it } }
            brain.setLogin(LOGIN)
            val req = brain.requests()
            assertEquals(ListActions.ALL, req.lists.map { it.action })
            for (l in req.lists) assertTrue(l.action, brain.readList(l.action, fixture("${l.action}.json")) > 0)
            summary = brain.buildCatalogue(NOW)
            catalogue = brain.saveCatalogue()
        }

        @AfterClass
        @JvmStatic
        fun close() = brain.close()

        private suspend fun fails(kind: String, what: String, block: suspend () -> Unit) {
            try {
                block()
                fail("$what: expected a $kind error")
            } catch (e: BrainException) {
                assertEquals(what, kind, e.kind)
                assertFalse("$what: the error shows the password", e.message!!.contains(LOGIN.password))
            }
        }
    }

    @Test
    fun beforeACatalogueOrALogin() = runBlocking<Unit> {
        val fresh = RustBrain.create()
        try {
            fails("no-login", "requests without a login") { fresh.requests() }
            fails("no-catalogue", "home without a catalogue") { fresh.home(20513) }
            fails("no-catalogue", "save without a catalogue") { fresh.saveCatalogue() }
            assertNull(fresh.summary())
        } finally {
            fresh.close()
        }
    }

    @Test
    fun provider() = runBlocking<Unit> {
        val req = brain.requests()
        assertTrue(req.account.startsWith("http://line.example.test:8080/player_api.php?username=tester&password=made-up-pw"))
        assertTrue(req.lists.all { it.url.endsWith("&action=${it.action}") })
        assertFalse("a logged request shows no login", req.toString().contains("made-up-pw"))
        assertEquals("GET http://line.example.test:8080/player_api.php?username=tester&password=*** failed", brain.mask("GET ${req.account} failed"))
        assertEquals("line.example.test", brain.hostOf("http://line.example.test:8080/"))

        val acc = brain.readAccount(fixture("account.json"), TZ)
        assertTrue(acc.state == AccountState.ACTIVE || acc.state == AccountState.EXPIRED)
        val refused = brain.readAccount(fixture("account_refused.json"), TZ)
        assertEquals(AccountState.REFUSED, refused.state)
        assertEquals("The provider did not accept this username and password.", refused.refusedText)
        fails("parse", "an answer that is not Xtream") { brain.readAccount("<html>not xtream</html>", TZ) }
        assertEquals(ProviderLine("Checking…", 0), brain.providerLine(ProviderState.Checking, TZ))
        assertEquals(ProviderLine("Can't be reached", 2), brain.providerLine(ProviderState.Unreachable, TZ))
        assertEquals("Login not accepted", brain.providerLine(ProviderState.Checked(refused), TZ).status)
        assertEquals("Sat 12 Dec · 21:04", brain.clockLabel(NOW, 0))
        assertEquals("Today 20:04", brain.syncedLabel(NOW - 3600, NOW, 0))
    }

    @Test
    fun catalogueSavesAndLoads() = runBlocking<Unit> {
        assertTrue(summary.channels > 0 && summary.movies > 0 && summary.series > 0)
        assertEquals(NOW, summary.lastSynced)
        assertEquals(summary, brain.summary())
        assertTrue(catalogue.size > 100)
        val text = catalogue.decodeToString()
        assertFalse("no password in the saved catalogue", text.contains(LOGIN.password))
        assertFalse("no login in the saved catalogue", text.contains(LOGIN.username + "/"))
        fails("parse", "a broken list") { brain.readList(ListActions.VOD_STREAMS, "{not json") }

        val other = RustBrain.create()
        try {
            assertEquals(summary, other.loadCatalogue(catalogue))
            assertNull("unknown catalogue bytes", other.loadCatalogue("{\"format\":\"other\"}".encodeToByteArray()))
            assertEquals(summary, other.loadCatalogue(catalogue))
            assertArrayEquals("the same bytes come back", catalogue, other.saveCatalogue())
            assertEquals(brain.titles(Lists.MOVIES, emptyMap(), 0, 1000), other.titles(Lists.MOVIES, emptyMap(), 0, 1000))
        } finally {
            other.close()
        }
    }

    @Test
    fun browsing() = runBlocking<Unit> {
        val home = brain.home(20513)
        assertTrue(home.banner.size in 1..5)
        assertTrue(home.banner.all { it.kicker == "Movie · Recently added" })
        assertTrue(home.rows.all {
            when (it) {
                is HomeRow.Continue -> it.tiles.size in 1..60
                is HomeRow.Posters -> it.tiles.size in 1..60
                is HomeRow.Live -> it.tiles.size in 1..10
            }
        })

        val cats = brain.liveCategories(emptyMap())
        assertEquals(listOf("Favourites", "All"), cats.take(2).map { it.name })
        val all = brain.channels("All", emptyMap(), 0, 1000)
        assertEquals(summary.channels, all.total)
        val page = brain.channels("All", emptyMap(), 1, 2)
        assertEquals(1, page.from)
        assertEquals(all.items.drop(1).take(2), page.items)
        val ch = all.items[0]
        assertTrue(ch.versions.isNotEmpty())
        assertEquals(ch, brain.channel(ch.id))
        fails("invalid", "unknown channel") { brain.channel("st99999") }

        for (list in listOf(Lists.LIVE, Lists.MOVIES, Lists.SERIES)) {
            val f = brain.filters(list, emptyMap())
            assertTrue("$list filters start at All", f.all { it.value == null && it.shown == "All" })
            if (f.isEmpty()) continue
            val vals = brain.filterValues(list, f[0].facet, emptyMap())
            assertTrue("$list ${f[0].facet} has values", vals.size >= 2)
            val chosen = mapOf(f[0].facet to vals[0].value)
            assertEquals(vals[0].label, brain.filters(list, chosen).first { it.facet == f[0].facet }.shown)
            val total = if (list == Lists.LIVE) brain.channels("All", chosen, 0, 5).total else brain.titles(list, chosen, 0, 5).total
            assertEquals("$list count matches the filter value", vals[0].count, total)
        }

        val movies = brain.titles(Lists.MOVIES, emptyMap(), 0, 1000)
        assertEquals(summary.movies, movies.total)
        val m = movies.items[0]
        assertEquals("m0", m.id)
        assertEquals(TitleKind.MOVIE, m.kind)
        val d = brain.detail(m.id)
        assertEquals(TitleKind.MOVIE, d.kind)
        assertEquals(PlayTarget(m.id, "Play"), d.play)
        assertTrue(d.fromCategories.startsWith("Provider category: "))
        assertEquals(emptyList<String>(), d.seasons)
        assertTrue(brain.movieUrl(m.id, 0).startsWith("http://line.example.test:8080/movie/tester/made-up-pw/"))
        assertTrue(brain.liveUrl(ch.id, 0).endsWith(".ts"))
    }

    @Test
    fun seriesAndEpisodes() = runBlocking<Unit> {
        val s = brain.titles(Lists.SERIES, emptyMap(), 0, 1000).items[0]
        var sd = brain.detail(s.id)
        assertEquals(TitleKind.SERIES, sd.kind)
        assertEquals(PlayTarget("${s.id}:1:1", "Play S1 E1"), sd.play)
        assertTrue(brain.episodesRequest(s.id).contains("action=get_series_info&series_id="))
        brain.readEpisodes(s.id, fixture("series_info.json"))
        sd = brain.detail(s.id, 1)
        assertTrue(sd.seasons.isNotEmpty() && sd.season == 1 && sd.episodes.isNotEmpty())
        assertEquals("${s.id}:1:1", sd.episodes[0].key)
        assertTrue(sd.episodes.all { it.title.isNotEmpty() })
        assertTrue(brain.episodeUrl("${s.id}:1:1").startsWith("http://line.example.test:8080/series/tester/made-up-pw/"))
    }

    @Test
    fun watchStateListsMarksAndSaves() = runBlocking<Unit> {
        val m = brain.titles(Lists.MOVIES, emptyMap(), 0, 1000).items[1]
        val before = synchronized(saves) { saves.size }
        brain.savePosition(m.id, 600.0, 0.0, NOW)
        assertEquals("no length, nothing saved", before, synchronized(saves) { saves.size })
        brain.savePosition(m.id, 600.0, 6000.0, NOW)
        assertEquals(SaveWhat.LIBRARY, synchronized(saves) { saves.last().what })
        assertEquals(Progress(600.0, 6000.0, 10.0, false), brain.progress(m.id))
        assertEquals(595.0, brain.startPosition(m.id), 0.0)
        assertEquals("Resume from 9:55", brain.detail(m.id).play.label)
        val first = brain.home(20513).rows[0]
        assertTrue(first is HomeRow.Continue)
        assertEquals("1:30:00 left", (first as HomeRow.Continue).tiles.first { it.id == m.id }.sub)
        assertTrue(brain.history().any { it.id == m.id && it.key == m.id })
        brain.removeFromContinue(m.id)
        assertNull(brain.progress(m.id))

        assertTrue(brain.setInMyList(m.id, true, NOW))
        assertTrue(brain.isInMyList(m.id))
        assertTrue(brain.myList().any { it.id == m.id })
        assertEquals("In my list", brain.detail(m.id).listLabel)
        assertFalse(brain.setInMyList(m.id, false, NOW))

        val ch = brain.channels("All", emptyMap(), 0, 1).items[0]
        // Continue watching live TV: the channel and the version it played in, under Continue watching
        brain.watchedChannel(ch.id, ch.versions.size - 1, NOW)
        val live = brain.home(20513).rows.filterIsInstance<HomeRow.Live>().single()
        assertEquals("Continue watching live TV", live.title)
        assertEquals(ch.id, live.tiles[0].id)
        assertEquals(ch.versions.size - 1, live.tiles[0].version)
        assertTrue(live.tiles[0].sub.startsWith("${ch.num}"))
        brain.removeRecentChannel(ch.id)
        assertTrue(brain.home(20513).rows.none { it is HomeRow.Live })
        assertTrue(brain.setFavourite(ch.id, true, NOW))
        assertTrue(brain.favouriteChannels().any { it.id == ch.id })
        assertFalse(brain.setFavourite(ch.id, false, NOW))

        fails("invalid", "intro ending before it starts") { brain.setIntro(m.id, 90.0, 30.0) }
        brain.setIntro(m.id, 30.0, 90.0)
        brain.setOutro(m.id, 120.0)
        assertEquals(SkipMarks(Intro(30.0, 90.0), 120.0), brain.marks(m.id))
        assertEquals(SkipOffer.Intro("Skip intro", 90.0), brain.skipOffer(m.id, 40.0, 6000.0))
        assertEquals(SkipOffer.Next("Skip credits", null), brain.skipOffer(m.id, 5950.0, 6000.0))
        assertNull(brain.skipOffer(m.id, 1000.0, 6000.0))
        brain.clearMarks(m.id)
        assertEquals(SkipMarks(), brain.marks(m.id))
    }

    @Test
    fun settingsAndTheSettingsFile() = runBlocking<Unit> {
        val set = brain.settings()
        assertEquals(
            listOf(SettingKeys.AUTOSKIP, SettingKeys.AUDIO, SettingKeys.SUBS, SettingKeys.TEXT_SIZE, SettingKeys.MATCHES),
            set.map { it.key },
        )
        val textSize = set.first { it.key == SettingKeys.TEXT_SIZE }
        assertEquals("Text size", textSize.title)
        assertEquals(listOf("Large", "Medium", "Small"), textSize.choices.sorted())

        val m = brain.titles(Lists.MOVIES, emptyMap(), 0, 1).items[0]
        brain.setInMyList(m.id, true, NOW)
        val file = brain.exportSettings("Home", listOf(ProviderLibrary("Away", null)))
        assertFalse(file.contains(LOGIN.password) || file.contains("line.example.test"))

        val other = RustBrain.create()
        try {
            other.loadCatalogue(catalogue)
            val pre = other.previewImport(file, "Home", emptyList())
            assertTrue(pre.changes)
            assertTrue(pre.lines.any { it.startsWith("Home: ") })
            fails("file", "not a settings file") { other.previewImport("{}", "Home", emptyList()) }
            val res = other.mergeImport(file, "Home", emptyList())
            assertTrue(res.settings.isNotEmpty())
            assertTrue(other.isInMyList(m.id))
            assertFalse(other.previewImport(file, "Home", emptyList()).changes)
        } finally {
            other.close()
        }
        brain.setInMyList(m.id, false, NOW)
    }

    @Test
    fun aNewerSearchOvertakesAnOlderOne() = runBlocking<Unit> {
        val m = brain.titles(Lists.MOVIES, emptyMap(), 0, 1).items[0]
        val older = async { brain.search("a") }
        val newer = async { brain.search(m.title) }
        assertNull("the older search is overtaken", older.await())
        val r = newer.await()
        assertNotNull(r)
        assertEquals(m.title, r!!.query)
        assertTrue(r.movies.any { it.id == m.id })
        assertTrue(brain.suggestions(2027).contains("ramadan 2027 egypt"))
    }

    @Test
    fun arabicAndEmojiCrossUnchanged() = runBlocking<Unit> {
        val s = "بيت الرمال 🎬 café"
        assertEquals(s, brain.mask(s))
    }

    /** Live TV › Matches through the brain: beIN's public sample answers (core/tests/fixtures). */
    @Test
    fun matches() = runBlocking<Unit> {
        val now = 1_797_620_400L // Fri 18 Dec 2026 19:00 UTC, inside the sample's days
        brain.loadMatches(null)
        val due = brain.matchesDue(now, 7, false)
        assertTrue(due.channels!!.contains("/api/opta/tv-channel"))
        assertNull(due.schedule)
        assertTrue(due.userAgent.isNotEmpty())
        val before = synchronized(saves) { saves.size }
        assertTrue(brain.matchesFromAnswer("channels", fixture("bein_tv_channel.json"), now).ok)
        val saved = synchronized(saves) { saves.drop(before).last { it.what == SaveWhat.MATCHES } }
        assertTrue(saved.bytes.decodeToString().contains("beIN SPORTS 1"))
        assertEquals("loading", brain.matchesView("All", now, 7).state)
        // the made-up provider has no beIN channel: the cards show, with no channel to open
        assertTrue(brain.matchesFromAnswer("schedule", fixture("bein_tv_event.json"), now).ok)
        val v = brain.matchesView("All", now, 7)
        assertEquals("ok", v.state)
        assertEquals("All", v.filters.first())
        val card = v.groups.first().cards.first()
        assertTrue(card.home.isNotEmpty() && card.homeInitials.isNotEmpty() && card.time.matches(Regex("\\d\\d:\\d\\d")))
        assertEquals("Not in your channels", card.note)
        assertEquals(0, brain.logoFromAnswer(LogoStep("tsdb", card.home, "https://example.test"), null, now))
        assertTrue(brain.logoSteps("All", now, 7, 5).size in 1..5)
        // a failed download: the saved schedule stays, marked
        assertFalse(brain.matchesFromAnswer("schedule", null, now).ok)
        assertTrue(brain.matchesView("All", now, 7).stale.startsWith("Schedule from "))
        assertTrue(brain.settings().any { it.key == SettingKeys.MATCHES && it.value == "On" })
    }
}
