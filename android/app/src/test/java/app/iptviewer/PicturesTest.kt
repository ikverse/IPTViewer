package app.iptviewer

import android.graphics.Bitmap
import org.junit.Assert.assertNull
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertEquals
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CoroutineScope
import app.iptviewer.services.Services
import app.iptviewer.core.Page
import app.iptviewer.core.Filters
import app.iptviewer.core.Brain
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.pressKey
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import app.iptviewer.core.Facets
import app.iptviewer.core.Lists
import app.iptviewer.nav.Route
import app.iptviewer.playback.Panel
import app.iptviewer.services.FakeServices
import app.iptviewer.services.MSG_REFRESHED
import app.iptviewer.services.MSG_REFRESH_FAILED
import app.iptviewer.services.RefreshState
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.ui.focus.LocalForceKeyboard
import app.iptviewer.ui.focus.LocalForceKeyboardAttached
import app.iptviewer.ui.layout.Hinge
import app.iptviewer.ui.layout.Posture
import kotlinx.coroutines.runBlocking
import org.junit.Rule
import app.iptviewer.wide.LocalClock
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.io.FileOutputStream

/**
 * Draws every screen on the fakes at the sizes the app must fit, into app/build/pictures/<size>/.
 * Nothing here is checked against a saved picture: the pictures are for looking at.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36])
@OptIn(ExperimentalTestApi::class)
class PicturesTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private class Scene(
        val name: String,
        val start: Route,
        val keyboard: Boolean = false,
        /** a hardware keyboard attached (Settings lists the shortcuts) */
        val keysAttached: Boolean = false,
        val keys: Int = 2,
        val runFor: Long = 1200,
        /** set the state as the app starts rather than after it has drawn (screens that keep their first frame in the pictures) */
        val early: Boolean = false,
        val setup: suspend (FakeServices) -> Unit = {},
        val after: (AppState, FakeServices) -> Unit = { _, _ -> },
        /** keys pressed after the Down presses (keyboard scenes) */
        val path: List<Key> = emptyList(),
    )

    private val now = 1_797_000_000L

    /** The top bar's clock in the pictures: Fri 18 Dec, 21:04 (local time). */
    private val CLOCK = java.util.Calendar.getInstance().apply { set(2026, 11, 18, 21, 4, 0) }.timeInMillis

    private suspend fun watched(s: FakeServices) {
        val b = s.brain
        b.savePosition("m1", 2300.0, 5856.0, now - 3600)
        b.savePosition("s1:1:3", 900.0, 2530.0, now - 7200)
        b.savePosition("m0", 4100.0, 5856.0, now - 90000)
        b.setInMyList("s0", true, now - 500)
        b.setInMyList("m3", true, now - 400)
    }

    private val screens = listOf(
        Scene("01-providers", Route.Providers),
        Scene("02-sign-in", Route.SignIn()),
        Scene("03-sync", Route.Sync(), runFor = 700),
        Scene("04-expired", Route.Expired),
        Scene("05-home", Route.Home, setup = ::watched),
        Scene("06-home-profile-menu", Route.Home, setup = ::watched, early = true, after = { a, _ -> a.profileOpen = true }),
        Scene("07-home-tile-menu", Route.Home, setup = ::watched, early = true, after = { a, _ -> a.tileMenu = TileMenu("m1", "The Lantern Keeper", false, "m1") }),
        Scene("08-home-ask-remove", Route.Home, setup = ::watched, early = true, after = { a, _ -> a.askRemoveContinue("m1", "The Lantern Keeper") }),
        Scene("09-home-offline", Route.Home, setup = { watched(it); it.setOnline(false) }),
        Scene("10-home-keyboard-focus", Route.Home, keyboard = true, keys = 0, setup = ::watched),
        Scene("10b-live-keyboard-focus", Route.Live, keyboard = true, keys = 3, after = { a, _ -> a.liveCategory = "All" }),
        Scene("10c-detail-keyboard-focus", Route.Detail("s1"), keyboard = true, keys = 1, setup = ::watched),
        Scene("11-live-favourites-empty", Route.Live),
        Scene("12-live-all", Route.Live, after = { a, _ -> a.liveCategory = "All" }),
        // Live TV › Matches (as the PC has it, 2026-12-18)
        Scene("12b-live-matches", Route.Live, after = { a, _ -> a.liveCategory = "Matches" }),
        Scene("13-live-filter-open", Route.Live, after = { a, _ -> a.liveCategory = "All"; a.filters.getValue(Lists.LIVE).press(Facets.QUALITY) }),
        Scene("14-live-channel-menu", Route.Live, after = { a, _ ->
            a.liveCategory = "All"
            a.channelMenu = ChannelMenu("st2", "Gulf Sports 1", listOf("4K", "FHD", "HD", "LOW 2M"), false, "Sports")
        }),
        Scene("15-movies", Route.Movies),
        Scene("16-movies-filter-open", Route.Movies, early = true, after = { a, _ -> a.filters.getValue(Lists.MOVIES).press(Facets.LANGUAGE) }),
        Scene("17-series", Route.Series),
        Scene("18-detail-movie", Route.Detail("m1"), setup = ::watched),
        Scene("19-detail-series", Route.Detail("s1"), setup = ::watched),
        Scene("20-detail-series-arabic", Route.Detail("s0"), setup = ::watched),
        Scene("21-my-list", Route.MyList, setup = ::watched),
        Scene("22-my-list-empty", Route.MyList),
        Scene("23-search-start", Route.Search),
        Scene("24-search-results", Route.Search, runFor = 1500, after = { a, _ -> a.searchQuery = "harbour" }),
        Scene("25-search-arabic", Route.Search, runFor = 1500, after = { a, _ -> a.searchQuery = "بيت" }),
        Scene("26-search-none", Route.Search, runFor = 1500, after = { a, _ -> a.searchQuery = "zzzz" }),
        Scene("27-settings", Route.Settings),
        Scene("28-player-movie", Route.Player(PlayRequest(PlayKind.MOVIE, "m3"))),
        Scene("29-player-resume", Route.Player(PlayRequest(PlayKind.MOVIE, "m1")), setup = ::watched),
        Scene("30-player-episode-panel", Route.Player(PlayRequest(PlayKind.EPISODE, "s1:1:3")), setup = ::watched,
            after = { a, _ -> a.player?.open(Panel.EPISODES) }),
        Scene("31-player-live", Route.Player(PlayRequest(PlayKind.LIVE, "st2", 0, "Sports"))),
        Scene("32-player-live-channels", Route.Player(PlayRequest(PlayKind.LIVE, "st2", 0, "Sports")),
            after = { a, _ -> a.player?.open(Panel.CHANNELS) }),
        Scene("33-player-settings", Route.Player(PlayRequest(PlayKind.EPISODE, "s1:1:3")), after = { a, _ -> a.player?.open(Panel.SETTINGS) }),
        Scene("34-player-tracks", Route.Player(PlayRequest(PlayKind.MOVIE, "m3")), after = { a, _ -> a.player?.open(Panel.TRACKS) }),
        Scene("35-player-quality", Route.Player(PlayRequest(PlayKind.LIVE, "st2", 0, "Sports")), after = { a, _ -> a.player?.open(Panel.QUALITY) }),
        Scene("36-player-error", Route.Player(PlayRequest(PlayKind.MOVIE, "m3")), after = { _, s -> s.player.fail() }),
    )

    @Test fun phoneUpright() = shoot("phone-412x915", 412, 915, screens)
    @Test fun phoneSideways() = shoot("phone-915x412", 915, 412, screens)
    @Test fun foldableOpen() = shoot("foldable-840x900", 840, 900, screens)
    @Test fun tablet() = shoot("tablet-1280x800", 1280, 800, screens)

    /** The refresh button (not in the mockup) resting, turning, then its tick or warning sign with the toast. */
    private val refreshScenes = listOf(
        Scene("50-refresh-idle", Route.Home),
        Scene("51-refresh-turning", Route.Home, after = { _, s -> s.refreshButton.show(RefreshState.BUSY) }),
        Scene("52-refresh-done", Route.Home, runFor = 600, after = { a, s -> s.refreshButton.show(RefreshState.OK); a.showToast(MSG_REFRESHED) }),
        Scene("53-refresh-failed", Route.Home, runFor = 600, after = { a, s -> s.refreshButton.show(RefreshState.FAILED); a.showToast(MSG_REFRESH_FAILED) }),
    )

    /** The tile buttons: always with touch (a filled heart: in My list); with a mouse only on the highlighted tile. Settings with a keyboard attached. */
    private val inputScenes = listOf(
        Scene("60-tiles-touch", Route.Movies, setup = ::watched),
        Scene("61-tiles-mouse", Route.Movies, setup = ::watched, after = { a, _ -> a.mouse = true }),
        Scene("62-home-mouse", Route.Home, setup = ::watched, after = { a, _ -> a.mouse = true }),
        Scene("63-settings-keyboard", Route.Settings, keysAttached = true),
        // the play/pause sign in the middle, a moment after pausing; the mute button and volume bar are in every player picture
        Scene("64-player-pause-sign", Route.Player(PlayRequest(PlayKind.MOVIE, "m3")), runFor = 150, after = { a, _ -> a.player?.togglePause() }),
        Scene("65-search-qualities", Route.Search, runFor = 1500, after = { a, _ -> a.searchQuery = "the" }),
    )

    @Test
    fun tileButtonsAndKeys() {
        shoot("phone-412x915", 412, 915, inputScenes)
        shoot("tablet-1280x800", 1280, 800, inputScenes)
        shoot("foldable-840x900", 840, 900, inputScenes)
    }

    /** Live TV's preview with the channel's real qualities (the preview shows from 1000 dp wide). */
    private val qualityScenes = listOf(
        Scene("66-live-qualities", Route.Live, after = { a, _ -> a.liveCategory = "All" }),
        Scene(
            "67-live-quality-keyboard", Route.Live, keyboard = true, keys = 3, after = { a, _ -> a.liveCategory = "All" },
            // from the category "All": the first channel, its star, the picture, down onto the qualities, then the second
            path = listOf(Key.DirectionRight, Key.DirectionRight, Key.DirectionRight, Key.DirectionDown, Key.DirectionRight),
        ),
    )

    @Test
    fun liveQualities() {
        shoot("tablet-1280x800", 1280, 800, qualityScenes)
    }

    @Test
    fun refreshButton() {
        shoot("phone-412x915", 412, 915, refreshScenes)
        shoot("tablet-1280x800", 1280, 800, refreshScenes)
    }

    /** The fakes, with one film and one channel added above all others once [added]: every id moves by one. */
    private class Growing(val fake: FakeServices) : Services by fake {
        var added = false

        private fun <T> grow(page: Page<T>, from: Int, id: (T) -> String, with: (T, String) -> T): Page<T> {
            if (!added || page.items.isEmpty()) return page
            val moved = page.items.map { with(it, up(id(it))!!) }
            val new = with(page.items[0], id(page.items[0]).replace(Regex("[0-9]+"), "0"))
            return Page(from, if (from == 0) listOf(new) + moved else moved, page.total + 1)
        }

        fun up(id: String): String? = Regex("[0-9]+").replace(id) { (it.value.toInt() + 1).toString() }

        override val brain: Brain = object : Brain by fake.brain {
            override suspend fun titles(list: String, chosen: Filters, from: Int, count: Int) =
                grow(fake.brain.titles(list, chosen, from, count), from, { it.id }, { t, id -> t.copy(id = id) })
            override suspend fun channels(category: String, filters: Filters, from: Int, count: Int) =
                grow(fake.brain.channels(category, filters, from, count), from, { it.id }, { c, id -> c.copy(id = id) })
        }
    }

    /** A refresh that adds an item above the others, on the real screens with a remote: the focus stays on its title. */
    private fun keeps(w: Int, h: Int, start: Route, place: String, downs: Int) {
        RuntimeEnvironment.setQualifiers("w${w}dp-h${h}dp-" + (if (w > h) "land" else "port") + "-xhdpi")
        val services = Growing(FakeServices(startAt = start, syncStepMs = 300))
        var app: AppState? = null
        compose.mainClock.autoAdvance = false
        InstrumentationRegistry.getInstrumentation().setInTouchMode(false)
        ActivityScenario.launch(ComponentActivity::class.java).use { sc ->
            sc.onActivity { act ->
                act.setContent {
                    CompositionLocalProvider(LocalForceKeyboard provides true, LocalClock provides CLOCK) {
                        App(services, onState = { app = it; it.liveCategory = "All" })
                    }
                }
            }
            compose.mainClock.advanceTimeBy(600)
            val a = app!!
            fun press(k: Key) {
                compose.onRoot().performKeyInput { pressKey(k) }
                compose.mainClock.advanceTimeBy(300)
                compose.waitForIdle()
            }
            // to the first item (a wide Live TV has its categories on the left), then further down
            for (k in List(8) { Key.DirectionDown } + Key.DirectionRight + List(20) { Key.Tab }) if (a.focused == null) press(k)
            repeat(downs) { press(Key.DirectionDown) }
            val spot = a.focused
            assertNotNull("the keys are on an item ($w, $start)", spot)
            assertEquals(place, spot!!.substringBefore('|'))
            sc.onActivity {
                services.added = true
                CoroutineScope(Dispatchers.Unconfined).launch { a.replaceLists { { ids -> ids.map { services.up(it) } } } }
            }
            repeat(10) { compose.mainClock.advanceTimeBy(100); compose.waitForIdle() }
            assertEquals(1, a.lists)
            assertNull("the focus was given back", a.refocus)
            assertEquals(place + "|" + services.up(spot.substringAfter('|')), a.focused)
        }
    }

    @Test fun aRefreshKeepsTheFocusMoviesPhone() = keeps(412, 915, Route.Movies, "grid", 1)
    @Test fun aRefreshKeepsTheFocusMoviesWide() = keeps(1280, 800, Route.Movies, "grid", 1)
    @Test fun aRefreshKeepsTheFocusLivePhone() = keeps(412, 915, Route.Live, "live", 3)
    @Test fun aRefreshKeepsTheFocusLiveWide() = keeps(1280, 800, Route.Live, "live", 3)

    @Test
    fun tabletop() {
        // the fold across the middle, half opened: video above it, controls below
        val density = 2f
        val hinge = Hinge(Rect(0f, 450 * density - 1, 840 * density, 450 * density + 1), horizontal = true, halfOpened = true, separating = true)
        val player = screens.filter { it.name.contains("player") }
        shoot("tabletop-840x900", 840, 900, player, Posture(hinge))
        shoot("tabletop-840x900", 840, 900, listOf(Scene("40-home-tabletop", Route.Home, setup = ::watched)), Posture(hinge))
    }

    private fun shoot(folder: String, w: Int, h: Int, scenes: List<Scene>, posture: Posture = Posture.Flat) {
        RuntimeEnvironment.setQualifiers("w${w}dp-h${h}dp-" + (if (w > h) "land" else "port") + "-xhdpi")
        val out = File("build/pictures/$folder").apply { mkdirs() }
        // while working on a few screens: build/pictures-only.txt names the scenes to shoot (one per line)
        val only = File("build/pictures-only.txt").takeIf { it.exists() }?.readLines()?.map { it.trim() }?.filter { it.isNotEmpty() }
        for (scene in scenes) {
            if (only != null && only.none { scene.name.startsWith(it) }) continue
            val services = FakeServices(startAt = scene.start, syncStepMs = 300)
            runBlocking { scene.setup(services) }
            var app: AppState? = null
            compose.mainClock.autoAdvance = false
            // a remote or keyboard takes the window out of touch mode, which lets the controls take focus
            InstrumentationRegistry.getInstrumentation().setInTouchMode(!scene.keyboard)
            ActivityScenario.launch(ComponentActivity::class.java).use { sc ->
                sc.onActivity { act ->
                    act.setContent {
                        CompositionLocalProvider(
                            LocalForceKeyboard provides if (scene.keyboard) true else null,
                            LocalForceKeyboardAttached provides if (scene.keysAttached) true else null,
                            LocalClock provides CLOCK,
                        ) {
                            App(services, posture, onState = { app = it; if (scene.early) scene.after(it, services) })
                        }
                    }
                }
                compose.mainClock.advanceTimeBy(400)
                if (!scene.early) compose.runOnIdle { scene.after(app!!, services) }
                if (scene.keyboard) {
                    // a remote's first arrow puts the focus on the screen; the second moves it on
                    repeat(scene.keys) {
                        compose.onRoot().performKeyInput { pressKey(Key.DirectionDown) }
                        compose.mainClock.advanceTimeBy(200)
                    }
                    for (k in scene.path) {
                        compose.onRoot().performKeyInput { pressKey(k) }
                        compose.mainClock.advanceTimeBy(200)
                    }
                }
                compose.mainClock.advanceTimeBy(scene.runFor)
                compose.waitForIdle()
                sc.onActivity { act ->
                    val view = act.window.decorView
                    val bmp = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
                    view.draw(Canvas(bmp))
                    FileOutputStream(File(out, scene.name + ".png")).use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
                }
            }
        }
    }
}
