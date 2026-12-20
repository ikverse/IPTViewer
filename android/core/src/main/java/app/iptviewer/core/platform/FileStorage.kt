// The real Storage: files in the app's private folder. Make one with an Android Context:
//
//     val storage = FileStorage(context)            // <files>/iptviewer/
//
// Folder layout (names are the provider id or key, escaped so any text is a safe file name):
//
//     iptviewer/providers/<provider>/catalogue.bin    the catalogue's bytes
//     iptviewer/providers/<provider>/library.txt      watch state, My list, favourites, marks
//     iptviewer/providers/<provider>/settings.txt     the settings
//     iptviewer/providers/<provider>/frames/<key>.jpg the "where I left off" pictures (not in the contract yet)
//     iptviewer/app/<key>.txt                         app-wide values
//     iptviewer/posters/<key>                         looked-up posters (not in the contract yet)
//
// Every write goes to a temporary file first, is flushed to the disk, then renamed over the
// old one, so a kill in the middle of a save leaves the old file whole. Removing a provider
// removes its folder. Logins are not here: they are in the LoginStore.
package app.iptviewer.core.platform

import android.content.Context
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class FileStorage(private val root: File) : Storage {
    constructor(context: Context) : this(File(context.applicationContext.filesDir, "iptviewer"))

    private val providersDir = File(root, "providers")
    private val appDir = File(root, "app")
    private val postersDir = File(root, "posters")
    private val lock = Any()

    private var cleaned = false

    private fun providerDir(p: ProviderId) = File(providersDir, FileNames.encode(p))
    private fun textFile(p: ProviderId, key: TextKey) = File(providerDir(p), if (key == TextKey.LIBRARY) "library.txt" else "settings.txt")
    private fun catalogueFile(p: ProviderId) = File(providerDir(p), "catalogue.bin")
    private fun frameFile(p: ProviderId, key: String) = File(File(providerDir(p), "frames"), FileNames.encode(key) + ".jpg")

    private suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) {
        try {
            synchronized(lock) {
                if (!cleaned) {
                    cleaned = true
                    // temporary files left by a save that was cut short
                    runCatching { root.walkTopDown().filter { it.isFile && it.name.endsWith(TMP) }.forEach { it.delete() } }
                }
                block()
            }
        } catch (e: IOException) {
            throw PlatformException(PlatformException.Kind.STORAGE, "Could not save on this phone: its storage may be full.")
        } catch (e: SecurityException) {
            throw PlatformException(PlatformException.Kind.STORAGE, "This phone did not allow the app to save.")
        }
    }

    // ------------------------------------------------------------------------ the contract

    override suspend fun saveCatalogue(provider: ProviderId, bytes: ByteArray) = io { AtomicFiles.write(catalogueFile(provider), bytes) }
    override suspend fun loadCatalogue(provider: ProviderId): ByteArray? = io { AtomicFiles.read(catalogueFile(provider)) }
    override suspend fun removeCatalogue(provider: ProviderId) = io { deleteFile(catalogueFile(provider)) }

    override suspend fun saveText(provider: ProviderId, key: TextKey, text: String) =
        io { AtomicFiles.write(textFile(provider, key), text.toByteArray(Charsets.UTF_8)) }

    override suspend fun loadText(provider: ProviderId, key: TextKey): String? =
        io { AtomicFiles.read(textFile(provider, key))?.toString(Charsets.UTF_8) }

    override suspend fun removeText(provider: ProviderId, key: TextKey) = io { deleteFile(textFile(provider, key)) }

    override suspend fun providers(): List<ProviderId> = io {
        providersDir.listFiles().orEmpty()
            .filter { dir -> dir.isDirectory && dir.walkTopDown().any { it.isFile && !it.name.endsWith(TMP) } }
            .mapNotNull { FileNames.decode(it.name) }
            .sorted()
    }

    override suspend fun removeProvider(provider: ProviderId) = io {
        val dir = providerDir(provider)
        if (dir.exists() && !dir.deleteRecursively()) throw IOException("could not remove")
    }

    override suspend fun saveApp(key: String, value: String) =
        io { AtomicFiles.write(File(appDir, FileNames.encode(key) + ".txt"), value.toByteArray(Charsets.UTF_8)) }

    override suspend fun loadApp(key: String): String? =
        io { AtomicFiles.read(File(appDir, FileNames.encode(key) + ".txt"))?.toString(Charsets.UTF_8) }

    override suspend fun removeApp(key: String) = io { deleteFile(File(appDir, FileNames.encode(key) + ".txt")) }

    // ------------------------------------------------------------------------ not in the contract yet

    /** Keeps the "where I left off" picture of one title ([key]: the brain's id for it). */
    suspend fun saveFrame(provider: ProviderId, key: String, jpeg: ByteArray) = io { AtomicFiles.write(frameFile(provider, key), jpeg) }

    suspend fun loadFrame(provider: ProviderId, key: String): ByteArray? = io { AtomicFiles.read(frameFile(provider, key)) }

    suspend fun removeFrame(provider: ProviderId, key: String) = io { deleteFile(frameFile(provider, key)) }

    /** Keeps a looked-up poster ([key]: what it was looked up by), shared by every provider. */
    suspend fun savePoster(key: String, bytes: ByteArray) = io { AtomicFiles.write(File(postersDir, FileNames.encode(key)), bytes) }

    suspend fun loadPoster(key: String): ByteArray? = io { AtomicFiles.read(File(postersDir, FileNames.encode(key))) }

    private fun deleteFile(f: File) {
        if (f.exists() && !f.delete()) throw IOException("could not remove")
    }

    private companion object {
        const val TMP = ".tmp"
    }
}

/** File names for any provider id or key: letters, digits, '-' and '_' stay; everything else is %XX (UTF-8). */
object FileNames {
    fun encode(name: String): String {
        val sb = StringBuilder()
        for (b in name.toByteArray(Charsets.UTF_8)) {
            val c = b.toInt() and 0xFF
            if (c in 'a'.code..'z'.code || c in 'A'.code..'Z'.code || c in '0'.code..'9'.code || c == '-'.code || c == '_'.code) {
                sb.append(c.toChar())
            } else {
                sb.append('%').append("0123456789ABCDEF"[c shr 4]).append("0123456789ABCDEF"[c and 15])
            }
        }
        // an empty name still needs a file name
        return if (sb.isEmpty()) "%" else sb.toString()
    }

    fun decode(file: String): String? {
        if (file == "%") return ""
        val out = java.io.ByteArrayOutputStream()
        var i = 0
        while (i < file.length) {
            val c = file[i]
            if (c == '%') {
                if (i + 3 > file.length) return null
                val hex = file.substring(i + 1, i + 3)
                out.write(hex.toIntOrNull(16) ?: return null)
                i += 3
            } else {
                out.write(c.code)
                i++
            }
        }
        return out.toString("UTF-8")
    }
}

/** Writes that a kill cannot leave half done. */
object AtomicFiles {
    fun write(target: File, bytes: ByteArray) {
        val dir = target.parentFile!!
        if (!dir.isDirectory && !dir.mkdirs() && !dir.isDirectory) throw IOException("no folder")
        val tmp = File(dir, target.name + ".tmp")
        FileOutputStream(tmp).use { out ->
            out.write(bytes)
            out.flush()
            out.fd.sync() // on the disk before the rename, so the rename never points at nothing
        }
        if (!tmp.renameTo(target)) {
            // Android (and Linux) replace the old file in one step above; Windows (the tests on
            // the PC) does not let rename replace a file, so it needs an explicit replacing move
            try {
                java.nio.file.Files.move(
                    tmp.toPath(), target.toPath(),
                    java.nio.file.StandardCopyOption.REPLACE_EXISTING, java.nio.file.StandardCopyOption.ATOMIC_MOVE,
                )
            } catch (e: Throwable) {
                tmp.delete()
                throw IOException("could not save")
            }
        }
    }

    fun read(f: File): ByteArray? = if (f.isFile) f.readBytes() else null
}
