// The "where I left off" pictures: one JPEG per position key (a movie id or an episode key),
// kept with the provider's other files (files/iptviewer/providers/<id>/frames/), so removing a
// provider removes them too. Each file name holds a hash of the key and the time it was taken:
// a newer picture gets a new name, so the image loader never shows an older one from its cache.
package app.iptviewer.services

import app.iptviewer.core.PosKey
import app.iptviewer.core.platform.FileNames
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class Frames(private val root: File, private val folder: String = "frames") {
    /** the open provider's pictures, by position key */
    private val known = ConcurrentHashMap<PosKey, File>()

    @Volatile
    private var provider: String? = null

    private fun dir(p: String) = File(File(File(root, "providers"), FileNames.encode(p)), folder)

    private fun hash(key: PosKey): String =
        MessageDigest.getInstance("SHA-1").digest(key.toByteArray(Charsets.UTF_8)).joinToString("") { "%02x".format(it) }.take(20)

    /** Follow the open provider: learn which keys have a picture (names are hash-time.jpg). */
    suspend fun open(p: String?, keys: suspend () -> List<PosKey>) {
        provider = p
        known.clear()
        if (p == null) return
        val files = withContext(Dispatchers.IO) { dir(p).listFiles()?.filter { it.name.endsWith(".jpg") }.orEmpty() }
        if (files.isEmpty()) return
        val byHash = files.groupBy { it.name.substringBefore('-') }
        for (k in keys()) byHash[hash(k)]?.maxByOrNull { it.name }?.let { known[k] = it }
    }

    /** The picture's address for the image loader, or null. */
    fun address(key: PosKey): String? = known[key]?.let { "file://" + it.absolutePath.replace('\\', '/') }

    /** Keeps [jpeg] as the picture of [key]; its address, or null when it could not. */
    suspend fun save(key: PosKey, jpeg: ByteArray): String? {
        val p = provider ?: return null
        val d = dir(p)
        val f = File(d, "${hash(key)}-${System.currentTimeMillis()}.jpg")
        return withContext(Dispatchers.IO) {
            d.mkdirs()
            val tmp = File(d, f.name + ".tmp")
            tmp.writeBytes(jpeg)
            if (!tmp.renameTo(f)) {
                tmp.delete()
                return@withContext null
            }
            known.put(key, f)?.delete()
            // pictures of this key left by a save that was cut short
            d.listFiles()?.filter { it.name.startsWith(hash(key) + "-") && it != f }?.forEach { it.delete() }
            address(key)
        }
    }

    suspend fun remove(key: PosKey) {
        val f = known.remove(key)
        val p = provider ?: return
        withContext(Dispatchers.IO) {
            f?.delete()
            dir(p).listFiles()?.filter { it.name.startsWith(hash(key) + "-") }?.forEach { it.delete() }
        }
    }

    /** Clear watch history: every picture of the open provider. */
    suspend fun removeAll() {
        known.clear()
        val p = provider ?: return
        withContext(Dispatchers.IO) { dir(p).deleteRecursively() }
    }

    fun has(key: PosKey) = known.containsKey(key)
}
