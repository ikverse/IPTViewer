// Auto update (not in the mockup, 2026-12-21), as on the PC: a release build looks at the GitHub
// Releases of ikverse/IPTViewer once a day, takes the newest one tagged android-vX.Y.Z that
// carries IPTViewer-Android.apk, and when its version is above this app's (build.gradle.kts)
// downloads it into the app's own files. "Install" hands it to Android's own installer, which
// always asks first. The PC and TV releases (pc-v…, tv-v…) are other apps: never looked at here.
//
// - Debug builds never look.
// - The download is checked before it is offered: its size, and that it is this app with a
//   higher versionCode (Android also refuses an APK signed with another key).
// - The first time, Android asks to allow IPTViewer to install apps (Install unknown apps).
package app.iptviewer.services

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.core.content.FileProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/** What Settings and Home show. [ready]: a downloaded version waiting for Install. */
data class UpdateState(val line: String = "", val ready: String? = null, val busy: Boolean = false)

/** The updater's state as the screens follow it (no updater: nothing to show). */
@Composable
fun updateState(u: Updater?): UpdateState = u?.state?.collectAsState()?.value ?: UpdateState()

/** A newer release to download. */
data class UpdateOffer(val version: String, val url: String, val size: Long)

class Updater(
    private val context: Context,
    private val scope: CoroutineScope,
    private val current: String,
    private val currentCode: Long,
    /** false in debug builds: they never look */
    private val enabled: Boolean,
    /** a video plays: the daily look waits (Check for updates does not) */
    private val playing: () -> Boolean = { false },
) {
    private val _state = MutableStateFlow(UpdateState())
    val state: StateFlow<UpdateState> = _state
    private var file: File? = null
    private val prefs = context.getSharedPreferences("update", Context.MODE_PRIVATE)

    /** At start and while the app runs: looks when a day has passed since the last look. */
    fun startDaily() {
        if (!enabled) return
        scope.launch {
            delay(10_000)
            while (true) {
                val last = prefs.getLong("last", 0L)
                val now = System.currentTimeMillis()
                if ((now - last >= DAY_MS || now < last) && !playing()) check()
                delay(60 * 60 * 1000L)
            }
        }
    }

    /** Settings › Check for updates, or Install when one is ready. */
    fun press(say: (String) -> Unit) {
        if (_state.value.ready != null) {
            install(say)
            return
        }
        if (!enabled) {
            _state.value = _state.value.copy(line = "Only in release builds")
            return
        }
        scope.launch { check() }
    }

    private suspend fun check() {
        if (_state.value.busy || _state.value.ready != null) return
        _state.value = UpdateState(line = "Checking…", busy = true)
        prefs.edit().putLong("last", System.currentTimeMillis()).apply()
        val result = runCatching {
            withContext(Dispatchers.IO) {
                val offer = newest(get(RELEASES), TAG_PREFIX, ASSET, current) ?: return@withContext null
                _state.value = UpdateState(line = "Downloading ${offer.version}…", busy = true)
                offer to download(offer)
            }
        }
        _state.value = result.fold(
            onSuccess = { got ->
                if (got == null) UpdateState(line = "Up to date")
                else {
                    file = got.second
                    UpdateState(line = "Version ${got.first.version} is ready", ready = got.first.version)
                }
            },
            onFailure = {
                // tried again in an hour, not a day
                prefs.edit().putLong("last", System.currentTimeMillis() - DAY_MS + 60 * 60 * 1000L).apply()
                UpdateState(line = "Couldn't check")
            },
        )
    }

    private fun get(url: String): String {
        val c = open(url)
        try {
            if (c.responseCode != 200) error("HTTP ${c.responseCode}")
            return c.inputStream.use { it.readBytes() }.decodeToString()
        } finally {
            c.disconnect()
        }
    }

    private fun open(url: String): HttpURLConnection =
        (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 20_000
            readTimeout = 60_000
            instanceFollowRedirects = true
            // GitHub's API refuses a request with no name
            setRequestProperty("User-Agent", "IPTViewer-Android/$current")
            setRequestProperty("Accept", "application/vnd.github+json")
        }

    private fun download(offer: UpdateOffer): File {
        val dir = File(context.filesDir, "updates").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val out = File(dir, ASSET)
        val c = open(offer.url)
        try {
            if (c.responseCode != 200) error("HTTP ${c.responseCode}")
            c.inputStream.use { inp -> out.outputStream().use { inp.copyTo(it) } }
        } finally {
            c.disconnect()
        }
        val n = out.length()
        // a cut-off download, or an APK that is not a newer IPTViewer, is never offered
        val info = context.packageManager.getPackageArchiveInfo(out.path, 0)
        @Suppress("DEPRECATION")
        val code = info?.let { if (Build.VERSION.SDK_INT >= 28) it.longVersionCode else it.versionCode.toLong() } ?: 0L
        if (n == 0L || (offer.size > 0 && n != offer.size) || info?.packageName != context.packageName || code <= currentCode) {
            out.delete()
            error("the download is not a newer IPTViewer ($n bytes, version code $code)")
        }
        return out
    }

    private fun install(say: (String) -> Unit) {
        val f = file?.takeIf { it.exists() } ?: run {
            _state.value = UpdateState(line = "Couldn't update")
            say("Couldn't update. Try again later.")
            return
        }
        // Android 8 and up: IPTViewer must be allowed to install apps, once
        if (Build.VERSION.SDK_INT >= 26 && !context.packageManager.canRequestPackageInstalls()) {
            say("Allow IPTViewer to install apps, then press Install again")
            val ask = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            runCatching { context.startActivity(ask) }
            return
        }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.updates", f)
        val open = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(open) }.onFailure { say("Couldn't open the installer") }
    }

    companion object {
        const val RELEASES = "https://api.github.com/repos/ikverse/IPTViewer/releases?per_page=50"
        const val TAG_PREFIX = "android-v"
        const val ASSET = "IPTViewer-Android.apk"
        private const val DAY_MS = 24 * 60 * 60 * 1000L

        /** "1.2.3" (or "1.2", "1") as numbers; anything else is no version. */
        fun parseVersion(s: String): List<Int>? {
            val parts = s.trim().split('.')
            if (parts.isEmpty() || parts.size > 3 || parts.any { p -> p.isEmpty() || !p.all { it in '0'..'9' } }) return null
            val n = parts.map { it.toIntOrNull() ?: return null }
            return n + List(3 - n.size) { 0 }
        }

        private fun above(a: List<Int>, b: List<Int>): Boolean {
            for (i in 0..2) if (a[i] != b[i]) return a[i] > b[i]
            return false
        }

        /**
         * The newest release in GitHub's list whose tag is [prefix] + a version above [current]
         * and that carries [asset] (drafts and pre-releases are left out).
         */
        fun newest(json: String, prefix: String, asset: String, current: String): UpdateOffer? {
            val list = Json.parseToJsonElement(json) as? JsonArray ?: error("the release list is not a list")
            var best: Pair<List<Int>, UpdateOffer>? = null
            val mine = parseVersion(current) ?: listOf(0, 0, 0)
            for (e in list) {
                val r = e as? JsonObject ?: continue
                if (r["draft"]?.jsonPrimitive?.booleanOrNull == true || r["prerelease"]?.jsonPrimitive?.booleanOrNull == true) continue
                val tag = r["tag_name"]?.jsonPrimitive?.content ?: continue
                if (!tag.startsWith(prefix)) continue
                val v = parseVersion(tag.removePrefix(prefix)) ?: continue
                if (!above(v, mine) || (best != null && !above(v, best.first))) continue
                val a = r["assets"]?.jsonArray?.map { it.jsonObject }?.firstOrNull { it["name"]?.jsonPrimitive?.content == asset } ?: continue
                val url = a["browser_download_url"]?.jsonPrimitive?.content ?: continue
                best = v to UpdateOffer(v.joinToString("."), url, a["size"]?.jsonPrimitive?.longOrNull ?: 0L)
            }
            return best?.second
        }
    }
}
