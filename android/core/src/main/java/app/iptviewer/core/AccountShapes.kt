// The IPTViewer account's shapes (2026-12-19, not in the mockup; docs/account-sync.md): the
// Kotlin side of the account part of samsung/contract/brain.d.ts. The brain builds every
// request and reads every answer; the app only sends them. The account's password is passed
// on once and never kept.
package app.iptviewer.core

import kotlinx.serialization.Serializable

/** "signIn", "create" or "reset" (the reset email). */
object AccountKind {
    const val SIGN_IN = "signIn"
    const val CREATE = "create"
    const val RESET = "reset"
}

/** A request the brain wants sent. */
@Serializable
data class HttpRequest(
    val method: String = "GET",
    val url: String = "",
    val headers: Map<String, String> = emptyMap(),
    val body: String = "",
) {
    override fun toString() = "HttpRequest($method)"
}

/** The saved account: its id, its email and the long-lived pass (never the password). */
@Serializable
data class SyncAccount(val uid: String = "", val email: String = "", val refresh: String = "") {
    override fun toString() = "SyncAccount"
}

/**
 * A provider as the account keeps it, its [password] too (2026-12-20; "" when this device has
 * none). [at]: Unix milliseconds of its last change; [removed]: it was removed (or renamed
 * away from) at [at]. Never logged: [toString] leaves the login out.
 */
@Serializable
data class SyncProvider(
    val name: String = "",
    val server: String = "",
    val username: String = "",
    val at: Long = 0,
    val removed: Boolean = false,
    val password: String = "",
) {
    override fun toString(): String = "SyncProvider($name, at=$at, removed=$removed)"
}

/** Signed in ([account] to save), the reset email sent ([note]), or the words to show ([error]). */
@Serializable
data class AccountAnswer(val account: SyncAccount? = null, val note: String? = null, val error: String? = null)

/** How a sync ended. */
@Serializable
data class SyncDone(
    val ok: Boolean = false,
    /** the saved pass no longer works: sign in again */
    val signedOut: Boolean = false,
    val message: String? = null,
    /** the merged providers */
    val providers: List<SyncProvider>? = null,
    /** the lists or settings here changed */
    val changed: Boolean = false,
    /** a renewed account to save */
    val account: SyncAccount? = null,
)

/** The next request to send, or how the sync ended. */
@Serializable
data class SyncNext(val send: HttpRequest? = null, val done: SyncDone? = null)
