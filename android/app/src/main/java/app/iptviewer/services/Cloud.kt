// The IPTViewer account on the phone (not in the mockup, 2026-12-19; docs/account-sync.md), as
// the PC and the Samsung app have it (samsung/app/cloud.ts): sign in, create an account, the
// reset email, Sync now, Sign out of sync, and the sync itself.
//
// The brain builds every request and reads every answer; this only sends them. The account's
// password is passed on once and never kept; what is kept (in the LoginStore, the Android
// Keystore, as "account") is the account's id, its email and the long-lived pass Firebase
// gives back.
//
// A sync: after signing in, on opening a provider, within a minute after a change, every 5
// minutes, and Sync now. It carries the providers (name, address, username: never a
// password), the shared settings and the open provider's lists. Providers that come from
// the account join the list with "Enter password".
package app.iptviewer.services

import app.iptviewer.core.AccountKind
import app.iptviewer.core.Brain
import app.iptviewer.core.HttpRequest
import app.iptviewer.core.Login
import app.iptviewer.core.SyncAccount
import app.iptviewer.core.SyncDone
import app.iptviewer.core.SyncProvider
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.LoginStore
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.SendAnswer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** The LoginStore's name for the account (provider ids are "p1", "p2" …). */
const val ACCOUNT_ENTRY = "account"
const val MSG_NEED_EMAIL = "Enter your email address."

/** A provider from the IPTViewer account, before its password is typed on this phone. */
const val MSG_ENTER_PASSWORD = "Enter password"

/** What the cloud needs from the rest of the app. */
interface CloudHost {
    /** the provider open now's name (null: none) */
    fun openName(): String?

    /** A provider removed on another device: its entry and login go; its lists stay here. */
    suspend fun forgetFromAccount(id: String)

    /** The providers changed ([firstStart]: there were none before). */
    suspend fun providersChanged(firstStart: Boolean)

    /** The lists or settings here changed: the screens load again. */
    fun libraryChanged()

    /** Words to show for a moment. */
    fun say(text: String)
}

class Cloud(
    private val brain: Brain,
    private val network: Network,
    private val logins: LoginStore,
    private val saved: SavedProviders,
    private val scope: CoroutineScope,
    private val host: CloudHost,
) {
    /** the signed-in account's email (null: signed out of sync) */
    @Volatile
    var email: String? = null
        private set

    /** Unix seconds of the last good sync */
    @Volatile
    var lastSynced: Long? = null
        private set

    @Volatile
    var busy = false
        private set

    @Volatile
    var failed = false
        private set

    private var again = false
    private var lastTry = 0L
    private var running: Job? = null

    /** Goes up whenever a sync starts or ends or the account changes. */
    val version = MutableStateFlow(0)

    private fun tell() {
        version.value++
    }

    /** At start: the saved account (no sync yet: the first comes with the open provider). */
    suspend fun start() {
        val s = runCatching { logins.load(ACCOUNT_ENTRY) }.getOrNull()
        if (s != null && s.server.isNotEmpty() && s.password.isNotEmpty()) {
            network.hideInErrors(listOf(s.password, s.username))
            runCatching { brain.accountSet(SyncAccount(s.server, s.username, s.password)) }
            email = s.username
        }
        lastTry = nowSeconds()
        tell()
    }

    private suspend fun send(r: HttpRequest): SendAnswer = try {
        network.send(r.method, r.url, r.body, SEND_MS, r.headers)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        SendAnswer(0, "")
    }

    private suspend fun keep(a: SyncAccount) {
        network.hideInErrors(listOf(a.refresh, a.email))
        runCatching { logins.save(ACCOUNT_ENTRY, Login(a.uid, a.email, a.refresh)) }
    }

    /** Sign in (or create the account): null when it worked, otherwise the words to show. */
    suspend fun signIn(typedEmail: String, typedPassword: String, create: Boolean): String? {
        val mail = typedEmail.trim()
        var password = typedPassword
        brain.accountCheck(mail, password)?.let { return it }
        network.hideInErrors(listOf(password))
        val kind = if (create) AccountKind.CREATE else AccountKind.SIGN_IN
        val req = brain.accountRequest(kind, mail, password)
        password = ""
        val r = send(req)
        val a = brain.accountAnswer(kind, r.status, r.body)
        val account = a.account ?: return a.error ?: ""
        // still signed in until the app closes if the Keystore refuses it
        keep(account)
        email = account.email
        failed = false
        tell()
        sync()
        return null
    }

    /** Forgot password?: the reset email. Whether it went, and the words to show. */
    suspend fun forgot(typedEmail: String): Pair<Boolean, String> {
        val mail = typedEmail.trim()
        if (mail.isEmpty()) return false to MSG_NEED_EMAIL
        brain.accountCheck(mail, "........")?.let { return false to it }
        val r = send(brain.accountRequest(AccountKind.RESET, mail, ""))
        val a = brain.accountAnswer(AccountKind.RESET, r.status, r.body)
        val note = a.note
        return if (note != null) true to note else false to (a.error ?: "")
    }

    /** Sign out of sync: the saved pass goes; the lists stay. */
    suspend fun signOut() {
        runCatching { logins.remove(ACCOUNT_ENTRY) }
        runCatching { brain.accountSet(null) }
        email = null
        lastSynced = null
        failed = false
        tell()
    }

    /** The line under "Signed in as". */
    suspend fun line(): String {
        if (busy) return "Syncing…"
        if (failed) return "Couldn't sync"
        val at = lastSynced ?: return "Not synced yet"
        val label = runCatching { brain.syncedLabel(at, nowSeconds()) }.getOrNull() ?: return "Not synced yet"
        return RealServices.syncedLine(label)
    }

    /** Once a minute: a sync every 5 minutes, or sooner after a change. Public for the tests. */
    suspend fun tick() {
        if (email == null || busy) return
        val due = nowSeconds() - lastTry >= SYNC_EVERY
        if (due || runCatching { brain.syncPending() }.getOrDefault(false)) sync()
    }

    /** A sync now (one at a time: one asked for meanwhile follows). */
    fun sync() {
        if (email == null) return
        synchronized(this) {
            if (busy) {
                again = true
                return
            }
            busy = true
        }
        lastTry = nowSeconds()
        tell()
        running = scope.launch {
            val d = try {
                run()
            } catch (e: CancellationException) {
                busy = false
                throw e
            } catch (e: Exception) {
                SyncDone()
            }
            finished(d)
        }
    }

    /** Waits for the sync running now and any that follows it (tests). */
    suspend fun idle() {
        while (true) {
            val j = running ?: return
            j.join()
            if (running === j && !busy) return
        }
    }

    private suspend fun run(): SyncDone {
        var step = brain.syncStart(saved.syncList(logins), host.openName())
        while (true) {
            val req = step.send ?: return step.done ?: SyncDone()
            val r = send(req)
            // the open provider's lists are merged only if it is still the one open
            step = brain.syncAnswer(r.status, r.body, host.openName())
        }
    }

    private suspend fun finished(d: SyncDone) {
        d.account?.let { keep(it) }
        when {
            d.signedOut -> {
                runCatching { logins.remove(ACCOUNT_ENTRY) }
                email = null
                lastSynced = null
                failed = false
                d.message?.takeIf { it.isNotEmpty() }?.let { host.say(it) }
            }
            d.ok -> {
                failed = false
                lastSynced = nowSeconds()
                d.providers?.let { runCatching { applyProviders(it) } }
                if (d.changed) host.libraryChanged()
            }
            else -> failed = true
        }
        val more = synchronized(this) {
            busy = false
            again.also { again = false }
        }
        tell()
        if (more) sync()
    }

    /**
     * The account's providers: new ones join the list, signed in with the account's password
     * (2026-12-20), or with "Enter password" when the account has none; ones removed on
     * another device leave it (their lists stay on this phone); a newer login from the
     * account replaces this phone's, and one with no password here takes the account's
     * address and username.
     */
    private suspend fun applyProviders(list: List<SyncProvider>) {
        val hadNone = saved.list.isEmpty()
        var changed = false
        for (r in list) {
            network.hideInErrors(listOf(r.username, r.password).filter { it.isNotEmpty() })
            val local = saved.list.firstOrNull { it.name.trim() == r.name }
            if (local != null && r.removed) {
                host.forgetFromAccount(local.id)
                changed = true
            } else if (local != null) {
                val login = runCatching { logins.load(local.id) }.getOrNull()
                val newer = r.at > local.at
                val fromAccount = Login(r.server, r.username, r.password)
                val takeLogin = r.password.isNotEmpty() && (login == null || (newer && login != fromAccount))
                if (takeLogin && runCatching { logins.save(local.id, fromAccount) }.isSuccess) {
                    local.server = r.server
                    local.username = r.username
                    local.at = maxOf(local.at, r.at)
                    changed = true
                } else if (login == null && newer && (local.server != r.server || local.username != r.username)) {
                    local.server = r.server
                    local.username = r.username
                    local.at = r.at
                    changed = true
                }
            } else if (!r.removed) {
                val id = saved.newId()
                if (r.password.isNotEmpty()) runCatching { logins.save(id, Login(r.server, r.username, r.password)) }
                saved.list += SavedProvider(id, r.name, r.server, null, r.username, r.at)
                changed = true
            }
        }
        for (r in list) {
            if (r.removed && saved.removed.none { it.name == r.name && it.at >= r.at }) saved.noteRemoved(r.name, r.at)
        }
        saved.save()
        if (changed) host.providersChanged(hadNone && saved.list.isNotEmpty())
    }

    companion object {
        /** A sync at least this often (seconds) while signed in. */
        const val SYNC_EVERY = 300L
        const val SEND_MS = 30_000L
    }
}
