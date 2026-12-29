package app.iptviewer

import app.iptviewer.core.Facets
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.Page
import app.iptviewer.nav.BackResult
import app.iptviewer.nav.Navigator
import app.iptviewer.nav.Route
import app.iptviewer.nav.Tab
import app.iptviewer.playback.clock
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.state.FilterRowState
import app.iptviewer.state.Paged
import app.iptviewer.ui.TextSize
import app.iptviewer.ui.layout.Hinge
import app.iptviewer.ui.layout.Posture
import app.iptviewer.ui.layout.WidthClass
import app.iptviewer.ui.layout.widthClassOf
import androidx.compose.ui.geometry.Rect
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The non-visual logic of the screens: navigation, the layout choice, the filter row, paging. */
class LogicTest {
    // ------------------------------------------------------------------ navigation

    @Test
    fun `tabs start a fresh history and Back walks it`() {
        val nav = Navigator()
        nav.go(Route.Detail("m1"))
        nav.go(Route.Player(PlayRequest(PlayKind.MOVIE, "m1")))
        assertEquals(3, nav.stack.size)
        assertEquals(BackResult.MOVED, nav.back())
        assertEquals(Route.Detail("m1"), nav.current)
        nav.tab(Tab.MOVIES)
        assertEquals(listOf<Route>(Route.Movies), nav.stack.toList())
        // Back on another tab goes Home; on Home it asks before leaving
        assertEquals(BackResult.MOVED, nav.back())
        assertEquals(Route.Home, nav.current)
        assertEquals(BackResult.EXIT_ASK, nav.back())
    }

    @Test
    fun `a first screen with nothing behind it leaves the app`() {
        val nav = Navigator(listOf(Route.Providers))
        assertEquals(BackResult.EXIT, nav.back())
        nav.reset(Route.Sync())
        assertEquals(1, nav.stack.size)
    }

    @Test
    fun `the same screen twice is one entry`() {
        val nav = Navigator()
        nav.go(Route.Search)
        nav.go(Route.Search)
        assertEquals(2, nav.stack.size)
    }

    @Test
    fun `where the app is survives being saved as text, without reopening the player`() {
        val nav = Navigator()
        nav.go(Route.Detail("s3"))
        nav.go(Route.SignIn("p2", canGoBack = true))
        nav.go(Route.Sync(refresh = true))
        nav.go(Route.Player(PlayRequest(PlayKind.EPISODE, "s3:2:5")))
        val back = Navigator.restore(nav.save())!!
        assertEquals(listOf(Route.Home, Route.Detail("s3"), Route.SignIn("p2", true), Route.Sync(true)), back.stack.toList())
    }

    @Test
    fun `every route reads back as itself`() {
        val all = listOf(
            Route.Home, Route.Live, Route.Movies, Route.Series, Route.Providers, Route.SignIn(), Route.SignIn("p1", true),
            Route.Sync(), Route.Expired, Route.Detail("m4"), Route.MyList, Route.Search, Route.Settings,
            Route.Player(PlayRequest(PlayKind.LIVE, "st2", 3, "Sports")), Route.Player(PlayRequest(PlayKind.EPISODE, "s1:1:2")),
        )
        for (r in all) assertEquals(r, Route.decode(r.encode()))
        assertNull(Route.decode("nonsense"))
        assertNull(Navigator.restore(emptyList()))
    }

    @Test
    fun `the bar shows on the four tabs only`() {
        assertTrue(Route.Live.bar)
        assertFalse(Route.Detail("m1").bar)
        assertFalse(Route.Settings.bar)
        assertTrue(Route.Providers.bare)
        assertEquals(Tab.SERIES, Route.Series.tab)
    }

    // ------------------------------------------------------------------ layout

    @Test
    fun `the layout follows the width, not the device`() {
        assertEquals(WidthClass.NARROW, widthClassOf(412f)) // phone upright
        assertEquals(WidthClass.NARROW, widthClassOf(599f)) // a narrow split-screen half
        assertEquals(WidthClass.WIDE, widthClassOf(600f))
        assertEquals(WidthClass.WIDE, widthClassOf(840f)) // unfolded
        assertEquals(WidthClass.WIDE, widthClassOf(915f)) // phone on its side
        assertEquals(WidthClass.WIDE, widthClassOf(1280f)) // tablet
    }

    @Test
    fun `tabletop is a half-opened fold across the screen`() {
        val across = Hinge(Rect(0f, 900f, 1800f, 900f), horizontal = true, halfOpened = true, separating = true)
        assertTrue(Posture(across).tabletop)
        assertEquals(across.bounds, Posture(across).horizontalGap)
        val flat = across.copy(halfOpened = false, separating = false)
        assertFalse(Posture(flat).tabletop)
        assertNull(Posture(flat).horizontalGap)
        val book = Hinge(Rect(900f, 0f, 930f, 1800f), horizontal = false, halfOpened = true, separating = true)
        assertFalse(Posture(book).tabletop)
        assertEquals(book.bounds, Posture(book).verticalGap)
        assertFalse(Posture.Flat.tabletop)
    }

    @Test
    fun `text size reads the setting's words`() {
        assertEquals(0.9f, TextSize.of("Small").scale)
        assertEquals(1.2f, TextSize.of("Large").scale)
        assertEquals(TextSize.MEDIUM, TextSize.of(null))
        assertEquals(TextSize.MEDIUM, TextSize.of("Huge"))
    }

    @Test
    fun `clock reads like the PC`() {
        assertEquals("0:00", clock(0.0))
        assertEquals("12:34", clock(754.0))
        assertEquals("1:02:03", clock(3723.9))
    }

    // ------------------------------------------------------------------ the filter row

    @Test
    fun `a filter opens its values, again closes them, a value closes them`() {
        val f = FilterRowState()
        f.press(Facets.LANGUAGE)
        assertEquals(Facets.LANGUAGE, f.open)
        assertTrue(f.fresh) // slides in from closed
        f.press(Facets.YEAR)
        assertEquals(Facets.YEAR, f.open)
        assertFalse(f.fresh) // switched, no slide
        f.press(Facets.YEAR)
        assertNull(f.open)
        f.press(Facets.YEAR)
        f.choose(Facets.YEAR, "2026")
        assertNull(f.open)
        assertEquals(mapOf(Facets.YEAR to "2026"), f.chosen)
        f.choose(Facets.LANGUAGE, Facets.OTHER)
        assertEquals(2, f.chosen.size)
        f.press(Facets.YEAR)
        f.choose(Facets.YEAR, null) // All
        assertEquals(mapOf(Facets.LANGUAGE to Facets.OTHER), f.chosen)
    }

    @Test
    fun `Back closes the open values first`() {
        val f = FilterRowState()
        assertFalse(f.close())
        f.press(Facets.GENRE)
        assertTrue(f.close())
        assertNull(f.open)
    }

    @Test
    fun `clear and dropping filters no longer offered`() {
        val f = FilterRowState(mapOf(Facets.GENRE to "Drama", Facets.ACTOR to "Someone"))
        f.press(Facets.ACTOR)
        f.keepOnly(listOf(Facets.GENRE, Facets.YEAR))
        assertEquals(mapOf(Facets.GENRE to "Drama"), f.chosen)
        assertNull(f.open)
        f.clear()
        assertTrue(f.chosen.isEmpty())
    }

    @Test
    fun `filter tab words`() {
        assertEquals("Language", FilterRowState.label(FilterInfo(Facets.LANGUAGE, null, "All")))
        assertEquals("Language: Arabic", FilterRowState.label(FilterInfo(Facets.LANGUAGE, "Arabic", "Arabic")))
        assertEquals("Year: Other", FilterRowState.label(FilterInfo(Facets.YEAR, Facets.OTHER, "Other")))
        assertEquals("Other", FilterRowState.valueLabel(Facets.OTHER, "anything"))
    }

    // ------------------------------------------------------------------ paging

    @Test
    fun `a long list arrives page by page to the end, with no cap`() = runTest {
        val all = (1..250).toList()
        val asked = mutableListOf<Int>()
        val p = Paged(100) { from, count -> asked += from; Page(from, all.drop(from).take(count), all.size) }
        p.reset()
        assertEquals(100, p.items.size)
        assertEquals(250, p.total)
        p.near(10) // far from the end: nothing more
        assertEquals(100, p.items.size)
        p.near(80)
        p.near(190)
        assertEquals(250, p.items.size)
        assertTrue(p.complete)
        p.more()
        assertEquals(listOf(0, 100, 200), asked)
        p.reset()
        assertEquals(100, p.items.size)
    }

    @Test
    fun `a list loaded again never empties and keeps what was loaded`() = runTest {
        var all = (1..250).toList()
        val sizes = mutableListOf<Int>()
        lateinit var p: Paged<Int>
        p = Paged(100) { from, count -> sizes += p.items.size; Page(from, all.drop(from).take(count), all.size) }
        p.reset()
        p.more()
        all = listOf(0) + all
        p.refresh()
        assertEquals(listOf(0, 100, 200), sizes)
        assertEquals((0..199).toList(), p.items.toList())
        assertEquals(251, p.total)
    }

    @Test
    fun `an empty list is complete at once`() = runTest {
        val p = Paged<Int>(50) { from, _ -> Page(from, emptyList(), 0) }
        p.reset()
        assertEquals(0, p.total)
        assertTrue(p.complete)
    }
}
