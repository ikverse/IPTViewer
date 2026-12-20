// FileStorage in a temporary folder: round trips, a save cut short, removing a provider.
package app.iptviewer.core.platform

import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FileStorageTest {
    private val root: File = Files.createTempDirectory("iptviewer-storage").toFile()

    @After
    fun cleanUp() {
        root.deleteRecursively()
    }

    private fun leftovers() = root.walkTopDown().filter { it.isFile && it.name.endsWith(".tmp") }.toList()

    @Test
    fun round_trips() = runBlocking {
        val s = FileStorage(root)
        val catalogue = ByteArray(3_000_000) { (it % 251).toByte() }
        s.saveCatalogue("p1", catalogue)
        s.saveText("p1", TextKey.LIBRARY, "{\"watched\":[\"عربي\",\"😀\"]}")
        s.saveText("p1", TextKey.SETTINGS, "{\"audio\":\"Arabic\"}")
        s.saveApp("lastProvider", "p1")

        assertArrayEquals(catalogue, s.loadCatalogue("p1"))
        assertEquals("{\"watched\":[\"عربي\",\"😀\"]}", s.loadText("p1", TextKey.LIBRARY))
        assertEquals("{\"audio\":\"Arabic\"}", s.loadText("p1", TextKey.SETTINGS))
        assertEquals("p1", s.loadApp("lastProvider"))

        // a second FileStorage on the same folder (the app started again) sees the same
        val again = FileStorage(root)
        assertArrayEquals(catalogue, again.loadCatalogue("p1"))
        assertEquals(listOf("p1"), again.providers())

        // replacing
        s.saveText("p1", TextKey.LIBRARY, "new")
        assertEquals("new", s.loadText("p1", TextKey.LIBRARY))
        assertTrue(leftovers().isEmpty())
    }

    @Test
    fun missing_things_are_null_and_removing_them_is_fine() = runBlocking {
        val s = FileStorage(root)
        assertNull(s.loadCatalogue("none"))
        assertNull(s.loadText("none", TextKey.SETTINGS))
        assertNull(s.loadApp("none"))
        s.removeCatalogue("none")
        s.removeText("none", TextKey.LIBRARY)
        s.removeApp("none")
        s.removeProvider("none")
        assertEquals(emptyList<String>(), s.providers())
    }

    @Test
    fun removing_pieces() = runBlocking {
        val s = FileStorage(root)
        s.saveCatalogue("p", byteArrayOf(1))
        s.saveText("p", TextKey.LIBRARY, "lib")
        s.removeCatalogue("p")
        assertNull(s.loadCatalogue("p"))
        assertEquals(listOf("p"), s.providers())
        s.removeText("p", TextKey.LIBRARY)
        assertEquals(emptyList<String>(), s.providers())
        s.saveApp("k", "v")
        s.removeApp("k")
        assertNull(s.loadApp("k"))
    }

    @Test
    fun removing_a_provider_removes_all_its_files() = runBlocking {
        val s = FileStorage(root)
        for (p in listOf("a", "b")) {
            s.saveCatalogue(p, byteArrayOf(1, 2, 3))
            s.saveText(p, TextKey.LIBRARY, "lib $p")
            s.saveText(p, TextKey.SETTINGS, "set $p")
            s.saveFrame(p, "movie:12", byteArrayOf(9))
        }
        s.saveApp("lastProvider", "a")
        s.savePoster("tt123", byteArrayOf(5))
        assertEquals(listOf("a", "b"), s.providers())

        s.removeProvider("a")

        assertEquals(listOf("b"), s.providers())
        assertNull(s.loadCatalogue("a"))
        assertNull(s.loadText("a", TextKey.LIBRARY))
        assertNull(s.loadText("a", TextKey.SETTINGS))
        assertNull(s.loadFrame("a", "movie:12"))
        assertFalse(File(root, "providers/a").exists())
        // others untouched
        assertEquals("lib b", s.loadText("b", TextKey.LIBRARY))
        assertArrayEquals(byteArrayOf(9), s.loadFrame("b", "movie:12"))
        assertEquals("a", s.loadApp("lastProvider"))
        assertArrayEquals(byteArrayOf(5), s.loadPoster("tt123"))
    }

    @Test
    fun a_save_cut_short_leaves_the_old_file_whole() = runBlocking {
        val s = FileStorage(root)
        s.saveText("p", TextKey.LIBRARY, "the good one")
        // what a kill in the middle of a save leaves: half a temporary file next to the old one
        val lib = root.walkTopDown().first { it.name == "library.txt" }
        File(lib.parentFile, "library.txt.tmp").writeText("{\"half")

        val afterRestart = FileStorage(root)
        assertEquals("the good one", afterRestart.loadText("p", TextKey.LIBRARY))
        assertTrue("the leftover is cleared", leftovers().isEmpty())
        afterRestart.saveText("p", TextKey.LIBRARY, "next")
        assertEquals("next", afterRestart.loadText("p", TextKey.LIBRARY))
    }

    @Test
    fun any_provider_id_is_a_safe_file_name() = runBlocking {
        val s = FileStorage(root)
        val ids = listOf("", "a/b", "..", "عربي 1", "x%y", "UPPER lower", "http://host:8080")
        for (id in ids) s.saveText(id, TextKey.SETTINGS, "v $id")
        assertEquals(ids.sorted(), s.providers())
        for (id in ids) assertEquals("v $id", s.loadText(id, TextKey.SETTINGS))
        // nothing escaped the providers folder
        assertTrue(root.listFiles()!!.all { it.name == "providers" })
        for (id in ids) assertEquals(id, FileNames.decode(FileNames.encode(id)))
    }
}
