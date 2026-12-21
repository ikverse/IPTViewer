package app.iptviewer

import app.iptviewer.services.Updater
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Auto update: which GitHub release is the newer Android one (services/Updater.kt). */
class UpdaterTest {
    private fun rel(tag: String, asset: String, pre: Boolean = false) =
        """{"tag_name":"$tag","draft":false,"prerelease":$pre,"assets":[{"name":"$asset","size":123,"browser_download_url":"https://github.com/x/$tag/$asset"}]}"""

    @Test
    fun versionsCompareByNumber() {
        assertEquals(listOf(1, 10, 0), Updater.parseVersion("1.10.0"))
        assertEquals(listOf(2, 0, 0), Updater.parseVersion("2"))
        assertNull(Updater.parseVersion("1.0.0-beta"))
        assertNull(Updater.parseVersion("1.2.3.4"))
    }

    @Test
    fun takesTheNewestAndroidReleaseOnly() {
        val json = listOf(
            rel("pc-v9.0.0", "IPTViewer-PC.exe"),
            rel("tv-v5.0.0", "IPTViewer-SamsungTV-unsigned.wgt"),
            rel("android-v1.2.0", Updater.ASSET),
            rel("android-v1.10.0", Updater.ASSET),
            rel("android-v3.0.0", Updater.ASSET, pre = true),
            rel("android-v4.0.0", "notes.txt"),
            rel("v2026.12.21", Updater.ASSET),
        ).joinToString(",", "[", "]")
        val o = Updater.newest(json, Updater.TAG_PREFIX, Updater.ASSET, "1.1.0")!!
        assertEquals("1.10.0", o.version)
        assertEquals("https://github.com/x/android-v1.10.0/IPTViewer-Android.apk", o.url)
        assertEquals(123L, o.size)
        assertNull(Updater.newest(json, Updater.TAG_PREFIX, Updater.ASSET, "1.10.0"))
    }
}
