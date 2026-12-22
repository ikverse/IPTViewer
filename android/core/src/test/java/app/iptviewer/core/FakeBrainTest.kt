package app.iptviewer.core

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The stand-in gives every screen something to show. */
class FakeBrainTest {
    @Test
    fun everyScreenHasData() = runBlocking<Unit> {
        val b = FakeBrain()
        val home = b.home(20513)
        assertTrue(home.banner.isNotEmpty())
        assertTrue(home.rows.size >= 4)
        assertTrue(b.channels("All", emptyMap(), 0, 100).items.any { it.versions.size > 3 })
        assertTrue(b.filters(Lists.MOVIES, emptyMap()).isNotEmpty())
        val s = b.titles(Lists.SERIES, emptyMap(), 0, 100).items.first { b.detail(it.id).seasons.size > 1 }
        assertTrue(b.detail(s.id).episodes.isNotEmpty())
        assertTrue(b.search("arabic")!!.movies.isNotEmpty())
        assertEquals("Text size", b.settings().last().title)
    }
}
