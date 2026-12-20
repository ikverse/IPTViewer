// The real SettingsFile: Export and Import of IPTViewer-settings.json through the system file
// picker (the Storage Access Framework), so the user chooses the folder or drive; the app
// needs no storage permission. The picker answers the activity, so the activity makes this
// once while it is created, before it is started (a property of the activity is fine):
//
//     class MainActivity : ComponentActivity() {
//         private val settingsFile = PickerSettingsFile(this)
//         ...
//     }
//
// Then `settingsFile.export(text)` and `settingsFile.import()` from any coroutine. One picker
// at a time: a second call while one is open waits for it.
package app.iptviewer.core.platform

import android.content.Context
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultCaller
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

class PickerSettingsFile(caller: ActivityResultCaller, context: Context) : SettingsFile {
    constructor(activity: ComponentActivity) : this(activity, activity)

    private val resolver by lazy { context.applicationContext.contentResolver }
    private val one = Mutex()
    private var answer: CompletableDeferred<Uri?>? = null

    private val createLauncher: ActivityResultLauncher<String> =
        caller.registerForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { answer?.complete(it) }

    private val openLauncher: ActivityResultLauncher<Array<String>> =
        caller.registerForActivityResult(ActivityResultContracts.OpenDocument()) { answer?.complete(it) }

    /** Shows the picker and waits for the user's choice (null: closed without choosing). */
    private suspend fun pick(launch: () -> Unit): Uri? = withContext(Dispatchers.Main.immediate) {
        val waiting = CompletableDeferred<Uri?>()
        answer = waiting
        try {
            launch()
            waiting.await()
        } catch (e: IllegalStateException) {
            // the activity is gone or not set up for pickers
            throw PlatformException(PlatformException.Kind.UNAVAILABLE, "The file picker could not be opened.")
        } catch (e: android.content.ActivityNotFoundException) {
            throw PlatformException(PlatformException.Kind.UNAVAILABLE, "This phone has no file picker.")
        } finally {
            if (answer === waiting) answer = null
        }
    }

    override suspend fun export(text: String): Boolean = one.withLock {
        val uri = pick { createLauncher.launch(SettingsFile.FILE_NAME) } ?: return@withLock false
        withContext(Dispatchers.IO) {
            try {
                // "wt": replace a file that was chosen again instead of writing over its start
                val out = resolver.openOutputStream(uri, "wt") ?: throw java.io.IOException()
                out.use { it.write(text.toByteArray(Charsets.UTF_8)) }
            } catch (e: Exception) {
                throw PlatformException(PlatformException.Kind.STORAGE, "The settings file could not be written there.")
            }
        }
        true
    }

    override suspend fun import(): String? = one.withLock {
        // some pickers call a .json file "octet-stream" or plain text
        val uri = pick { openLauncher.launch(arrayOf("application/json", "text/*", "application/octet-stream")) }
            ?: return@withLock null
        withContext(Dispatchers.IO) {
            try {
                val input = resolver.openInputStream(uri) ?: throw java.io.IOException()
                input.use { stream ->
                    val out = ByteArrayOutputStream()
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val r = stream.read(buf)
                        if (r == -1) break
                        out.write(buf, 0, r)
                        if (out.size() > MAX_BYTES) throw TooLarge()
                    }
                    out.toString("UTF-8").removePrefix("\uFEFF")
                }
            } catch (e: TooLarge) {
                throw PlatformException(PlatformException.Kind.OTHER, "This file is too large to be a settings file.")
            } catch (e: Exception) {
                throw PlatformException(PlatformException.Kind.OTHER, "This file could not be read.")
            }
        }
    }

    private class TooLarge : Exception()

    private companion object {
        /** A settings file with every watch state is well under a few megabytes. */
        const val MAX_BYTES = 20 * 1024 * 1024
    }
}
