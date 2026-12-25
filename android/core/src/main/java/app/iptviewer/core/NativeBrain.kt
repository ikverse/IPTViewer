package app.iptviewer.core

/**
 * The JNI calls of the brain library (`android/core/rust`, `libiptviewer_brain.so` on the
 * phone, `iptviewer_brain.dll` for the PC's unit tests). Every text crosses as UTF-8 bytes.
 * Answers are the brain's JSON (`{ "ok": …, "saves": … }` or `{ "err": … }`); null means the
 * brain stopped on the call. Only [RustBrain] uses this.
 */
internal object NativeBrain {
    private const val LIBRARY = "iptviewer_brain"

    @Volatile
    private var loaded = false

    fun load() {
        if (loaded) return
        synchronized(this) {
            if (!loaded) {
                System.loadLibrary(LIBRARY)
                loaded = true
            }
        }
    }

    @JvmStatic external fun create(): Long
    @JvmStatic external fun free(handle: Long)
    @JvmStatic external fun call(handle: Long, method: ByteArray, args: ByteArray): ByteArray?
    @JvmStatic external fun readList(handle: Long, action: ByteArray, text: ByteArray): ByteArray?
    @JvmStatic external fun readEpisodes(handle: Long, id: ByteArray, text: ByteArray): ByteArray?

    /** Empty when there is no catalogue; null when the brain stopped. */
    @JvmStatic external fun saveCatalogue(handle: Long): ByteArray?
    @JvmStatic external fun loadCatalogue(handle: Long, bytes: ByteArray): ByteArray?

    @JvmStatic external fun loadDetails(handle: Long, text: ByteArray)

    /** Null when the brain stopped. */
    @JvmStatic external fun detailsText(handle: Long): ByteArray?
    @JvmStatic external fun readRatings(handle: Long, piece: ByteArray): ByteArray?
}
