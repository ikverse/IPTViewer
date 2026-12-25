package app.iptviewer

import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.playback.EndRule
import app.iptviewer.playback.PlayerModel
import app.iptviewer.playback.PlayerWords
import app.iptviewer.player.FakePlayer
import app.iptviewer.services.FakeServices
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.state.RemoveRule
import app.iptviewer.state.SignInCheck
import app.iptviewer.state.SignInField
import app.iptviewer.state.SyncFailure
import app.iptviewer.ui.components.BannerButton
import app.iptviewer.ui.components.BannerRules
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The PC's behaviour on Android: the banner, the player's words and rules, Sign in, Remove provider. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class PcMatchTest {
    // ------------------------------------------------------------------ the Home banner

    @Test
    fun `the banner waits while a button is highlighted or a menu is open`() {
        assertFalse(BannerRules.paused(count = 5, held = false, menuOpen = false, dragged = false))
        assertTrue(BannerRules.paused(5, held = true, menuOpen = false, dragged = false))
        assertTrue(BannerRules.paused(5, held = false, menuOpen = true, dragged = false))
        assertTrue(BannerRules.paused(5, held = false, menuOpen = false, dragged = true))
        assertTrue(BannerRules.paused(1, held = false, menuOpen = false, dragged = false))
    }

    @Test
    fun `Left on Play and Right on Add to my list turn the banner, round the ends`() {
        assertEquals(4, BannerRules.turn(page = 0, count = 5, left = true, button = BannerButton.PLAY))
        assertEquals(1, BannerRules.turn(0, 5, left = false, button = BannerButton.LIST))
        assertEquals(0, BannerRules.turn(4, 5, left = false, button = BannerButton.LIST))
        // the other directions move the focus as usual
        assertNull(BannerRules.turn(2, 5, left = false, button = BannerButton.PLAY))
        assertNull(BannerRules.turn(2, 5, left = true, button = BannerButton.LIST))
        assertNull(BannerRules.turn(0, 5, left = true, button = BannerButton.INFO))
        assertNull(BannerRules.turn(0, 1, left = true, button = BannerButton.PLAY))
    }

    // ------------------------------------------------------------------ the player's words

    @Test
    fun `the player's words are the PC's`() {
        assertEquals("7 · Nile Sports · FHD", PlayerWords.liveKicker(7, "Nile Sports", "FHD"))
        assertEquals("7 · FHD", PlayerWords.liveKicker(7, null, "FHD"))
        assertEquals("Episode 3", PlayerWords.episodeTitle(3))
        assertEquals("+10s · 12:34", PlayerWords.seekToast(10.0, 754.0))
        assertEquals("−10s · 12:24", PlayerWords.seekToast(-10.0, 744.0))
        assertEquals("30% · 1:00:00", PlayerWords.jumpToast(3, 3600.0))
    }

    @Test
    fun `the time bar maps a drag to a place and a time`() {
        assertEquals(0.25f, PlayerWords.fraction(100f, 400f), 0.0001f)
        assertEquals(0f, PlayerWords.fraction(-30f, 400f), 0f) // dragged past the start
        assertEquals(1f, PlayerWords.fraction(900f, 400f), 0f) // past the end
        assertEquals(0f, PlayerWords.fraction(10f, 0f), 0f)
        assertEquals(1464.0, PlayerWords.secondsAt(0.25f, 5856.0), 0.0)
        assertEquals(0.0, PlayerWords.secondsAt(0.5f, 0.0), 0.0)
    }

    @Test
    fun `channels step through every channel in number order, round the ends`() {
        val all = listOf("a", "b", "c")
        assertEquals("b", PlayerWords.zapTo(all, "a", 1))
        assertEquals("c", PlayerWords.zapTo(all, "a", -1))
        assertEquals("a", PlayerWords.zapTo(all, "c", 1))
        assertNull(PlayerWords.zapTo(emptyList(), "a", 1))
    }

    private fun TestScope.player(s: FakeServices, request: PlayRequest): Pair<AppState, PlayerModel> {
        val app = AppState(s, Navigator(listOf(Route.Home, Route.Player(request))), backgroundScope)
        val model = PlayerModel(app, backgroundScope)
        model.attach()
        model.start(request)
        advanceTimeBy(500)
        runCurrent()
        return app to model
    }

    @Test
    fun `next channel leaves the category it was opened from, with the PC's top line and message`() = runTest {
        val s = FakeServices()
        // Gulf Sports 2 (4), opened from Sports: the next channel is 5, in News
        val (app, model) = player(s, PlayRequest(PlayKind.LIVE, "st3", 0, "Sports"))
        assertEquals("4 · Sports · FHD", model.info?.kicker)
        assertEquals("Sports", model.info?.shelf)
        model.hideIfIdle()
        assertFalse(model.controls)
        model.zap(1)
        advanceTimeBy(500)
        runCurrent()
        assertEquals("st4", model.info?.titleId)
        assertEquals("News", model.info?.shelf)
        assertFalse(model.controls) // hidden controls stay hidden
        assertEquals("5 · أخبار اليوم", app.toast)
        // from the last channel round to the first
        val (_, last) = player(FakeServices(), PlayRequest(PlayKind.LIVE, "st7", 0, "Arabic"))
        last.zap(1)
        advanceTimeBy(500)
        runCurrent()
        assertEquals("st0", last.info?.titleId)
    }

    @Test
    fun `a stream that fails says the player's own reason, at opening and later`() = runTest {
        // a player that knows no address: every open fails
        val deaf = object : HashMap<String, Double?>() {
            override fun put(key: String, value: Double?): Double? = null
        }
        val (_, model) = player(FakeServices(player = FakePlayer(deaf)), PlayRequest(PlayKind.MOVIE, "m3"))
        assertEquals("This stream isn’t playing", model.error)
        assertEquals("This stream could not be opened.", model.why)
        // one that starts, then breaks
        val s = FakeServices()
        val (_, second) = player(s, PlayRequest(PlayKind.MOVIE, "m3"))
        assertNull(second.error)
        s.player.fail("The connection was lost.")
        assertEquals("This stream isn’t playing", second.error)
        assertEquals("The connection was lost.", second.why)
    }

    @Test
    fun `a 10-second skip says where only while the controls are hidden`() = runTest {
        val (app, model) = player(FakeServices(), PlayRequest(PlayKind.MOVIE, "m3"))
        model.seekBy(10.0)
        assertNull(app.toast) // the time bar shows it
        model.hideIfIdle()
        model.seekBy(10.0)
        assertEquals("+10s · 0:20", app.toast)
        assertFalse(model.controls)
    }

    // ------------------------------------------------------------------ the end of a video

    @Test
    fun `a movie stops at its end, paused, and stays in the player`() = runTest {
        assertTrue(EndRule.staysAtEnd(live = false))
        assertFalse(EndRule.staysAtEnd(live = true))
        val s = FakeServices()
        val (app, model) = player(s, PlayRequest(PlayKind.MOVIE, "m3"))
        s.player.advance(10_000.0)
        advanceTimeBy(500)
        runCurrent()
        assertTrue(model.paused)
        assertTrue(model.controls)
        assertEquals(model.len, model.pos, 0.0)
        assertTrue(app.nav.current is Route.Player)
    }

    @Test
    fun `an episode stops at its end too, and does not start the next by itself`() = runTest {
        val s = FakeServices()
        val (app, model) = player(s, PlayRequest(PlayKind.EPISODE, "s1:1:3"))
        s.player.advance(100_000.0)
        advanceTimeBy(500)
        runCurrent()
        assertEquals("s1:1:3", model.info?.request?.id)
        assertEquals("Episode 3", model.info?.title)
        assertTrue(model.paused)
        assertTrue(app.nav.current is Route.Player)
    }

    // ------------------------------------------------------------------ Sign in

    @Test
    fun `Sign in asks for a name first, with the PC's words and field`() {
        val p = SignInCheck.check("", "http://a.example", "u", passwordEmpty = false, editing = false)!!
        assertEquals("Give this provider a name, for example Home.", p.message)
        assertEquals(SignInField.NAME, p.field)
    }

    @Test
    fun `a missing field gets one message and the cursor goes to the first empty one`() {
        val a = SignInCheck.check("Home", "", "u", passwordEmpty = true, editing = false)!!
        assertEquals("Enter the provider address, username and password.", a.message)
        assertEquals(SignInField.ADDRESS, a.field)
        assertEquals(SignInField.USERNAME, SignInCheck.check("Home", "http://a.example", " ", false, false)!!.field)
        assertEquals(SignInField.PASSWORD, SignInCheck.check("Home", "http://a.example", "u", true, false)!!.field)
        // editing: an empty password keeps the saved one
        assertNull(SignInCheck.check("Home", "http://a.example", "u", passwordEmpty = true, editing = true))
        assertEquals("Enter the provider address and username.", SignInCheck.check("Home", "", "u", true, editing = true)!!.message)
    }

    @Test
    fun `the address must look like http colon slash slash provider dot example`() {
        for (bad in listOf("provider.example:8080", "ftp://a.example", "http://localhost", "http://.example", "http://a example.com")) {
            val p = SignInCheck.check("Home", bad, "u", false, false)
            assertEquals(bad, "The address should look like http://provider.example:8080", p?.message)
            assertEquals(SignInField.ADDRESS, p?.field)
        }
        for (good in listOf("http://provider.example:8080", "https://a.b", " http://a.example ")) assertNull(good, SignInCheck.check("Home", good, "u", false, false))
    }

    @Test
    fun `a failed first download goes back to Sign in for that provider, with the message`() = runTest {
        val s = FakeServices()
        val app = AppState(s, Navigator(listOf(Route.Sync())), backgroundScope)
        val to = SyncFailure.signInAgain(app, "The lists could not be downloaded. Check your internet connection, then sign in again.")
        assertEquals(Route.SignIn(editId = s.openProvider.value!!.id, canGoBack = false, retry = true), to)
        assertEquals("The lists could not be downloaded. Check your internet connection, then sign in again.", app.signInError)
        // the route survives being saved as text
        assertEquals(to, Route.decode(to.encode()))
    }

    // ------------------------------------------------------------------ Remove provider

    @Test
    fun `Remove asks with a second press, not a box`() {
        val (armed, remove) = RemoveRule.press(null, "p1")
        assertEquals("p1", armed)
        assertFalse(remove)
        assertEquals(null to true, RemoveRule.press("p1", "p1"))
        // a press on another provider's Remove moves the question there
        assertEquals("p2" to false, RemoveRule.press("p1", "p2"))
        assertEquals("Press again to remove", RemoveRule.ARMED)
    }
}
