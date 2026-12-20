// What the Android platform offers the app and the screens: the parts of
// samsung/contract/platform.d.ts that Android needs. Interfaces only; the real ones are
// round 2's (the network, the app's private storage, the Android Keystore, the system file
// picker). In-memory stand-ins are in Fakes.kt. The player's
// contract is in :player (app.iptviewer.player.Player).
package app.iptviewer.core.platform

import app.iptviewer.core.Login

/** Removes a listener added with an `on…` call. */
typealias Unsubscribe = () -> Unit

/** A provider's own id, chosen by the app (never the login itself). */
typealias ProviderId = String

/**
 * Why a platform call failed. [message] is plain words, safe to show and to log: it never
 * contains a login or an address with a login in it.
 */
class PlatformException(
    val kind: Kind,
    message: String,
    /** the HTTP status when [kind] is [Kind.HTTP] */
    val status: Int? = null,
) : Exception(message) {
    enum class Kind {
        /** no answer within the time allowed */
        TIMEOUT,
        /** no network, or the server could not be reached */
        OFFLINE,
        /** the server answered with an error status ([status]) */
        HTTP,
        /** the request was cancelled (its coroutine was cancelled) */
        ABORTED,
        /** storage is full or not allowed */
        STORAGE,
        /** the feature does not exist here (or the user cancelled the file picker) */
        UNAVAILABLE,
        OTHER,
    }
}

// ---------------------------------------------------------------------------- network

/**
 * GET requests for the provider's lists, the episode lists and the poster lookups. Fails with
 * a [PlatformException] (TIMEOUT, OFFLINE, HTTP, ABORTED or OTHER). Cancelling the calling
 * coroutine cancels the request. Plain http must work: IPTV providers use it.
 */
interface Network {
    suspend fun getText(url: String, timeoutMs: Long = DEFAULT_TIMEOUT_MS, headers: Map<String, String> = emptyMap()): String
    suspend fun getBytes(url: String, timeoutMs: Long = DEFAULT_TIMEOUT_MS, headers: Map<String, String> = emptyMap()): ByteArray

    /**
     * [getText], calling [onBytes] with the bytes received so far while the answer arrives
     * (from a background thread, now and then, not for every read). A network that cannot
     * tell just answers.
     */
    suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String =
        getText(url, timeoutMs, headers)

    /**
     * Any request with a body (the IPTViewer account's POST and PATCH): the status and the
     * answer's text, whatever the status. Fails only with TIMEOUT, OFFLINE, ABORTED or OTHER.
     */
    suspend fun send(method: String, url: String, body: String, timeoutMs: Long = DEFAULT_TIMEOUT_MS, headers: Map<String, String> = emptyMap()): SendAnswer =
        throw PlatformException(PlatformException.Kind.UNAVAILABLE, "Sending is not available here.")

    /**
     * Words to hide in every error message from now on (the login's user name and password).
     * The platform also hides the user and password parts of any Xtream address on its own.
     */
    fun hideInErrors(secrets: List<String>)

    /** Whether the device has a network connection now. */
    fun online(): Boolean

    /** Called with false when the connection is lost and true when it comes back. */
    fun onOnlineChange(listener: (Boolean) -> Unit): Unsubscribe

    companion object {
        const val DEFAULT_TIMEOUT_MS = 30_000L
    }
}

/** What [Network.send] got back: the HTTP status and the answer's text. */
class SendAnswer(val status: Int, val body: String) {
    override fun toString() = "SendAnswer($status)"
}

// ---------------------------------------------------------------------------- storage

/** What is kept as text per provider: both are written by the brain ([app.iptviewer.core.SaveEvent]). */
enum class TextKey {
    /** watch state, My list, favourite channels and skip marks */
    LIBRARY,

    /** the settings (the brain's settings are shared; the app decides under which provider) */
    SETTINGS,
}

/**
 * The app's saved data, kept per provider in the app's private storage. The brain decides
 * the contents; storage only keeps them. Fails with kind STORAGE.
 */
interface Storage {
    /** The catalogue's bytes ([app.iptviewer.core.Brain.saveCatalogue]); replaces what was there. */
    suspend fun saveCatalogue(provider: ProviderId, bytes: ByteArray)

    /** The saved catalogue, or null if none. */
    suspend fun loadCatalogue(provider: ProviderId): ByteArray?

    suspend fun saveText(provider: ProviderId, key: TextKey, text: String)
    suspend fun loadText(provider: ProviderId, key: TextKey): String?
    suspend fun removeText(provider: ProviderId, key: TextKey)
    suspend fun removeCatalogue(provider: ProviderId)

    /** Providers that have anything saved. */
    suspend fun providers(): List<ProviderId>

    /** Removes everything saved for one provider (its login is removed through [LoginStore]). */
    suspend fun removeProvider(provider: ProviderId)

    /** App-wide values not tied to a provider (for example the last provider used). */
    suspend fun saveApp(key: String, value: String)
    suspend fun loadApp(key: String): String?
    suspend fun removeApp(key: String)
}

// ---------------------------------------------------------------------------- login storage

/**
 * Where logins are kept. On the phone they are encrypted with a key in the Android Keystore
 * ([Kind.KEYSTORE]); [Kind.MEMORY] is the stand-in (made-up logins only). Never logs a login.
 */
interface LoginStore {
    enum class Kind { KEYSTORE, MEMORY }

    val kind: Kind
    suspend fun save(provider: ProviderId, login: Login)
    suspend fun load(provider: ProviderId): Login?
    suspend fun remove(provider: ProviderId)
}

// ---------------------------------------------------------------------------- settings file

/**
 * Export and Import settings through the system file picker (the Samsung app uses a USB
 * stick instead). The picker needs the activity, so the real one is made by the app.
 */
interface SettingsFile {
    /** Asks where to save [text] (suggesting [FILE_NAME]) and writes it; false if the user cancelled. */
    suspend fun export(text: String): Boolean

    /** Asks which file to read; its text, or null if the user cancelled. Fails with OTHER if unreadable. */
    suspend fun import(): String?

    companion object {
        const val FILE_NAME = "IPTViewer-settings.json"
    }
}
