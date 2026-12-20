// In-memory stand-ins for the platform contracts, for screens and tests. Nothing here
// touches the network, the disk or the Keystore. Made-up logins only.
package app.iptviewer.core.platform

import app.iptviewer.core.Login
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.delay

/**
 * A network that answers from a map of address to text (for example the recorded answers in
 * `core/tests/fixtures`). An address it does not know fails with HTTP 404; [failures] makes an
 * address fail with any kind; [setOnline] (false) makes every request fail with OFFLINE.
 */
class FakeNetwork(
    answers: Map<String, String> = emptyMap(),
    private val latencyMs: Long = 0,
) : Network {
    val answers = ConcurrentHashMap(answers)
    val failures = ConcurrentHashMap<String, PlatformException>()

    /** Every address asked for, in order (tests only: these hold made-up logins). */
    val asked = CopyOnWriteArrayList<String>()

    private val secrets = CopyOnWriteArrayList<String>()
    private val listeners = CopyOnWriteArrayList<(Boolean) -> Unit>()

    @Volatile
    private var isOnline = true

    fun setOnline(on: Boolean) {
        isOnline = on
        for (l in listeners) l(on)
    }

    private fun hide(text: String): String = secrets.fold(text) { t, s -> if (s.isEmpty()) t else t.replace(s, "***") }

    override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String {
        asked += url
        if (latencyMs > 0) delay(latencyMs)
        if (!isOnline) throw PlatformException(PlatformException.Kind.OFFLINE, "There is no network connection.")
        failures[url]?.let { throw PlatformException(it.kind, hide(it.message ?: ""), it.status) }
        return answers[url] ?: throw PlatformException(PlatformException.Kind.HTTP, "The server answered 404 Not Found.", 404)
    }

    override suspend fun getBytes(url: String, timeoutMs: Long, headers: Map<String, String>): ByteArray =
        getText(url, timeoutMs, headers).encodeToByteArray()

    /** Answers [send]: a made-up service (the IPTViewer account's, in the tests). None: 404. */
    @Volatile
    var server: ((method: String, url: String, body: String, headers: Map<String, String>) -> SendAnswer)? = null

    /** Every request sent with a body, in order: method, address and body (tests only). */
    val sent = CopyOnWriteArrayList<Triple<String, String, String>>()

    override suspend fun send(method: String, url: String, body: String, timeoutMs: Long, headers: Map<String, String>): SendAnswer {
        sent += Triple(method, url, body)
        if (latencyMs > 0) delay(latencyMs)
        if (!isOnline) throw PlatformException(PlatformException.Kind.OFFLINE, "There is no network connection.")
        return server?.invoke(method, url, body, headers) ?: SendAnswer(404, "")
    }

    override fun hideInErrors(secrets: List<String>) {
        this.secrets += secrets
    }

    override fun online(): Boolean = isOnline

    override fun onOnlineChange(listener: (Boolean) -> Unit): Unsubscribe {
        listeners += listener
        return { listeners -= listener }
    }
}

/** Storage kept in memory. */
class FakeStorage : Storage {
    private val catalogues = ConcurrentHashMap<ProviderId, ByteArray>()
    private val texts = ConcurrentHashMap<Pair<ProviderId, TextKey>, String>()
    private val app = ConcurrentHashMap<String, String>()

    override suspend fun saveCatalogue(provider: ProviderId, bytes: ByteArray) {
        catalogues[provider] = bytes.copyOf()
    }

    override suspend fun loadCatalogue(provider: ProviderId): ByteArray? = catalogues[provider]?.copyOf()

    override suspend fun saveText(provider: ProviderId, key: TextKey, text: String) {
        texts[provider to key] = text
    }

    override suspend fun loadText(provider: ProviderId, key: TextKey): String? = texts[provider to key]

    override suspend fun removeText(provider: ProviderId, key: TextKey) {
        texts.remove(provider to key)
    }

    override suspend fun removeCatalogue(provider: ProviderId) {
        catalogues.remove(provider)
    }

    override suspend fun providers(): List<ProviderId> = (catalogues.keys + texts.keys.map { it.first }).distinct().sorted()

    override suspend fun removeProvider(provider: ProviderId) {
        catalogues.remove(provider)
        texts.keys.removeIf { it.first == provider }
    }

    override suspend fun saveApp(key: String, value: String) {
        app[key] = value
    }

    override suspend fun loadApp(key: String): String? = app[key]

    override suspend fun removeApp(key: String) {
        app.remove(key)
    }
}

/** Logins kept in memory (made-up logins only). */
class FakeLoginStore : LoginStore {
    private val logins = ConcurrentHashMap<ProviderId, Login>()
    override val kind = LoginStore.Kind.MEMORY

    override suspend fun save(provider: ProviderId, login: Login) {
        logins[provider] = login
    }

    override suspend fun load(provider: ProviderId): Login? = logins[provider]

    override suspend fun remove(provider: ProviderId) {
        logins.remove(provider)
    }
}

/**
 * A settings file in memory: [export] keeps the text in [saved]; [import] gives [toImport].
 * [cancel] makes both act as if the user closed the picker.
 */
class FakeSettingsFile(
    @Volatile var toImport: String? = null,
    @Volatile var cancel: Boolean = false,
) : SettingsFile {
    @Volatile
    var saved: String? = null
        private set

    override suspend fun export(text: String): Boolean {
        if (cancel) return false
        saved = text
        return true
    }

    override suspend fun import(): String? = if (cancel) null else toImport
}
