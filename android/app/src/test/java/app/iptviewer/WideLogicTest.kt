package app.iptviewer

import androidx.compose.ui.input.key.Key
import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.playback.FramePoster
import app.iptviewer.playback.PlayerKey
import app.iptviewer.playback.PlayerKeys
import app.iptviewer.services.FakeServices
import app.iptviewer.ui.components.tileButtonsShown
import app.iptviewer.ui.layout.Stage
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The wide (PC) layout's sums, the tile buttons, Back's return place, the player's keys, the frame-poster rule. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class WideLogicTest {
    // ------------------------------------------------------------------ the stage

    @Test
    fun `the zoom fits the PC's 1920 by 1080 stage, never below 0_66`() {
        assertEquals(1f, Stage.zoom(1920f, 1080f), 0.001f)
        assertEquals(1280f / 1920f, Stage.zoom(1280f, 800f), 0.001f) // a tablet: width decides
        assertEquals(0.66f, Stage.zoom(840f, 900f), 0.001f) // an open foldable: the floor
        assertEquals(0.66f, Stage.zoom(915f, 412f), 0.001f) // a phone held sideways
        assertEquals(1080f / 1080f, Stage.zoom(2560f, 1080f), 0.001f) // very wide: height decides
    }

    @Test
    fun `margins, preview, clock and upright follow the window's dp width`() {
        assertEquals(80f, Stage.margin(1280f), 0f)
        assertEquals(48f, Stage.margin(999f), 0f)
        assertTrue(Stage.livePreview(1000f))
        assertFalse(Stage.livePreview(999f))
        assertTrue(Stage.clockTimeOnly(899f))
        assertFalse(Stage.clockTimeOnly(900f))
        assertTrue(Stage.portrait(840f, 900f))
        assertFalse(Stage.portrait(1280f, 800f))
    }

    @Test
    fun `tap targets are at least 44 dp on screen`() {
        assertEquals(67f, Stage.tapPx(1f), 0f) // the PC's own 67 is enough at full size
        assertEquals(67f, Stage.tapPx(0.66f), 0f) // 67 * 0.66 = 44.2 dp
        assertTrue(Stage.tapPx(0.5f) * 0.5f >= 44f)
    }

    @Test
    fun `a row fills its width with tiles of at least the minimum`() {
        val (n, w) = Stage.fill(1760f, 190f, 24f)
        assertEquals(8, n)
        assertTrue(w >= 190f)
        assertEquals(1760f, n * w + (n - 1) * 24f, 0.5f)
    }

    // ------------------------------------------------------------------ tile buttons

    @Test
    fun `tile buttons always show with touch, else on the highlighted tile`() {
        assertTrue(tileButtonsShown(touch = true, highlighted = false))
        assertTrue(tileButtonsShown(touch = false, highlighted = true))
        assertFalse(tileButtonsShown(touch = false, highlighted = false))
    }

    @Test
    fun `the heart adds to My list and takes away again`() = runTest {
        val s = FakeServices()
        val app = AppState(s, Navigator(listOf(Route.Home)), this)
        app.heart("m1", listed = false)
        advanceUntilIdle()
        assertTrue(s.brain.isInMyList("m1"))
        app.heart("m1", listed = true)
        advanceUntilIdle()
        assertFalse(s.brain.isInMyList("m1"))
    }

    @Test
    fun `the X asks before removing from Continue watching`() = runTest {
        val app = AppState(FakeServices(), Navigator(listOf(Route.Home)), this)
        app.askRemoveContinue("m2", "A title")
        val c = app.confirm
        assertNotNull(c)
        assertEquals("Remove from Continue watching?", c!!.title)
        assertEquals("Remove", c.yes)
    }

    // ------------------------------------------------------------------ Back's return place

    @Test
    fun `Back from a title's page remembers it, so the grid returns to the same poster`() = runTest {
        val app = AppState(FakeServices(), Navigator(listOf(Route.Movies)), this)
        app.nav.go(Route.Detail("m3"))
        app.back()
        assertEquals(Route.Movies, app.nav.current)
        assertEquals("m3", app.returnTo)
    }

    @Test
    fun `Back that only closes a menu does not`() = runTest {
        val app = AppState(FakeServices(), Navigator(listOf(Route.Movies)), this)
        app.nav.go(Route.Detail("m3"))
        app.profileOpen = true
        app.back()
        assertNull(app.returnTo)
    }

    // ------------------------------------------------------------------ the player's keys

    private fun key(k: Key, live: Boolean = false, series: Boolean = false, hidden: Boolean = true, panel: Boolean = false) =
        PlayerKeys.action(k, live, series, hidden, panel)

    @Test
    fun `headset and media keys`() {
        assertEquals(PlayerKey.Pause, key(Key.MediaPlayPause))
        assertEquals(PlayerKey.Pause, key(Key.HeadsetHook))
        assertEquals(PlayerKey.Media(app.iptviewer.player.MediaButton.PLAY), key(Key.MediaPlay))
        assertEquals(PlayerKey.Media(app.iptviewer.player.MediaButton.PAUSE), key(Key.MediaPause))
        assertEquals(PlayerKey.Media(app.iptviewer.player.MediaButton.NEXT), key(Key.MediaNext, panel = true))
        assertEquals(PlayerKey.Media(app.iptviewer.player.MediaButton.PREVIOUS), key(Key.MediaPrevious, hidden = false))
    }

    @Test
    fun `Continue watching live TV - newest first, removable, cleared with the history`() = runTest {
        val b = app.iptviewer.core.FakeBrain()
        val chans = b.channels("All", emptyMap(), 0, 3).items
        b.watchedChannel(chans[0].id, 0, 1L)
        b.watchedChannel(chans[1].id, 1, 2L)
        b.watchedChannel(chans[0].id, 0, 3L)
        suspend fun live() = b.home(20513).rows.filterIsInstance<app.iptviewer.core.HomeRow.Live>().firstOrNull()
        val row = live()!!
        assertEquals("Continue watching live TV", row.title)
        assertEquals(listOf(chans[0].id, chans[1].id), row.tiles.map { it.id })
        assertEquals(1, row.tiles[1].version)
        b.removeRecentChannel(chans[0].id)
        assertEquals(listOf(chans[1].id), live()!!.tiles.map { it.id })
        b.clearHistory()
        assertNull(live())
    }

    @Test
    fun `the PC's player keys`() {
        assertEquals(PlayerKey.Pause, key(Key.Spacebar))
        assertEquals(PlayerKey.Pause, key(Key.K))
        assertEquals(PlayerKey.Mute, key(Key.M))
        assertEquals(PlayerKey.FullScreen, key(Key.F))
        assertEquals(PlayerKey.Tracks, key(Key.S))
        assertEquals(PlayerKey.Tracks, key(Key.A))
        assertEquals(PlayerKey.Skip(intro = true), key(Key.I))
        assertEquals(PlayerKey.Skip(intro = false), key(Key.O))
        assertEquals(PlayerKey.Jump(3), key(Key.Three))
        assertEquals(PlayerKey.Jump(0), key(Key.Zero))
        assertEquals(PlayerKey.Escape, key(Key.Escape))
        assertEquals(PlayerKey.Back, key(Key.Backspace))
    }

    @Test
    fun `keys that only fit some videos`() {
        assertNull(key(Key.C)) // channels: live only
        assertEquals(PlayerKey.Channels, key(Key.C, live = true))
        assertNull(key(Key.N)) // next episode: series only
        assertEquals(PlayerKey.NextEpisode, key(Key.N, series = true))
        assertNull(key(Key.I, live = true))
        assertNull(key(Key.Five, live = true))
    }

    @Test
    fun `arrows work the video only while the controls are hidden`() {
        assertEquals(PlayerKey.Seek(forward = true), key(Key.DirectionRight))
        assertEquals(PlayerKey.Seek(forward = false), key(Key.DirectionLeft))
        assertEquals(PlayerKey.Zap(1), key(Key.DirectionRight, live = true))
        assertEquals(PlayerKey.Volume(up = true), key(Key.DirectionUp))
        assertEquals(PlayerKey.Volume(up = false), key(Key.DirectionDown))
        assertNull(key(Key.DirectionRight, hidden = false))
        assertNull(key(Key.DirectionUp, hidden = false))
        assertEquals(PlayerKey.Show, key(Key.Enter))
        assertNull(key(Key.Enter, hidden = false))
    }

    @Test
    fun `a panel keeps the letters for itself`() {
        assertNull(key(Key.M, panel = true, hidden = false))
        assertNull(key(Key.Three, panel = true, hidden = false))
        assertEquals(PlayerKey.Back, key(Key.Backspace, panel = true, hidden = false))
        assertEquals(PlayerKey.Pause, key(Key.Spacebar, panel = true, hidden = false))
    }

    // ------------------------------------------------------------------ the frame poster

    @Test
    fun `a frame is taken about 10 percent in, after 3 s of playing, never live`() {
        assertFalse(FramePoster.due(pos = 500.0, len = 6000.0, live = false, played = 10.0)) // before 10%
        assertTrue(FramePoster.due(pos = 600.0, len = 6000.0, live = false, played = 10.0))
        assertFalse(FramePoster.due(pos = 600.0, len = 6000.0, live = false, played = 2.0)) // just opened
        assertTrue(FramePoster.due(pos = 3000.0, len = 6000.0, live = false, played = 3.0)) // resumed later on
        assertFalse(FramePoster.due(pos = 600.0, len = 6000.0, live = true, played = 10.0))
        assertFalse(FramePoster.due(pos = 0.0, len = 0.0, live = false, played = 10.0)) // no length yet
        assertTrue(FramePoster.due(pos = 1.0, len = 5.0, live = false, played = 3.0)) // short: 10% of 5 s
    }
}
