// The saved providers, as on the PC and the Samsung app (samsung/app/providers.ts): each one's
// id, name, server address and last sync time, kept as an app-wide value in storage. Logins are
// never here: each provider's login is in the LoginStore (the Android Keystore), under its id.
package app.iptviewer.services

import app.iptviewer.core.SyncProvider
import app.iptviewer.core.platform.LoginStore
import app.iptviewer.core.platform.Storage
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

/** One saved provider. [id] is made here ("p1", "p2" …), never from the login. */
data class SavedProvider(
    val id: String,
    var name: String,
    var server: String,
    var lastSynced: Long?,
    /**
     * the username a provider from the IPTViewer account came with, before its password is
     * typed here (a signed-in provider's username is in the LoginStore)
     */
    var username: String = "",
    /** Unix milliseconds of the last change the account syncs (0: none since it came) */
    var at: Long = 0,
)

class SavedProviders(private val storage: Storage) {
    val list = mutableListOf<SavedProvider>()

    /** providers removed or renamed (their old name), and when: the account removes them on the other devices too */
    val removed = mutableListOf<SyncProvider>()

    suspend fun load() {
        list.clear()
        removed.clear()
        val text = runCatching { storage.loadApp(LIST_KEY) }.getOrNull() ?: return
        val whole = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: return
        for (e in whole["removed"] as? JsonArray ?: JsonArray(emptyList())) {
            val o = e as? JsonObject ?: continue
            val name = (o["name"] as? JsonPrimitive)?.contentOrNull ?: continue
            val at = o["at"]?.jsonPrimitive?.longOrNull ?: continue
            removed += SyncProvider(name, at = at, removed = true)
        }
        val raw = whole["providers"] as? JsonArray ?: return
        for (e in raw) {
            val o = e as? JsonObject ?: continue
            val id = (o["id"] as? JsonPrimitive)?.contentOrNull ?: continue
            if (!VALID.matches(id) || get(id) != null) continue
            list += SavedProvider(
                id,
                (o["name"] as? JsonPrimitive)?.contentOrNull ?: "",
                (o["server"] as? JsonPrimitive)?.contentOrNull ?: "",
                o["lastSynced"]?.jsonPrimitive?.longOrNull,
                (o["username"] as? JsonPrimitive)?.contentOrNull ?: "",
                o["at"]?.jsonPrimitive?.longOrNull ?: 0,
            )
        }
    }

    suspend fun save() {
        val json = buildJsonObject {
            put("providers", buildJsonArray {
                for (p in list) add(buildJsonObject {
                    put("id", p.id)
                    put("name", p.name)
                    put("server", p.server)
                    put("lastSynced", p.lastSynced)
                    put("username", p.username)
                    put("at", p.at)
                })
            })
            put("removed", buildJsonArray {
                for (r in removed) add(buildJsonObject {
                    put("name", r.name)
                    put("at", r.at)
                })
            })
        }
        storage.saveApp(LIST_KEY, json.toString())
    }

    /** A name no longer used here (removed, or renamed away from), for the account. */
    fun noteRemoved(name: String, at: Long) {
        val n = name.trim()
        removed.removeAll { it.name == n }
        removed += SyncProvider(n, at = at, removed = true)
    }

    /**
     * The list as the IPTViewer account keeps it: name, address, username (the saved
     * login's, else the one it came with) and password (the saved login's, 2026-12-20), and
     * the removals.
     */
    suspend fun syncList(logins: LoginStore): List<SyncProvider> {
        val out = removed.filter { r -> list.none { it.name.trim() == r.name } }.toMutableList()
        for (p in list) {
            val l = runCatching { logins.load(p.id) }.getOrNull()
            out += SyncProvider(p.name.trim(), p.server, l?.username ?: p.username, p.at, password = l?.password ?: "")
        }
        return out
    }

    fun get(id: String): SavedProvider? = list.firstOrNull { it.id == id }

    /** An id no saved provider uses and nothing is stored under. */
    suspend fun newId(): String {
        val stored = runCatching { storage.providers() }.getOrDefault(emptyList())
        var n = 1
        while (true) {
            val id = "p$n"
            if (get(id) == null && id !in stored) return id
            n++
        }
    }

    suspend fun remove(id: String) {
        list.removeAll { it.id == id }
        save()
        if (lastOpen() == null) runCatching { storage.removeApp(LAST_KEY) }
    }

    /** The provider open when the app was last used (null if it is gone). */
    suspend fun lastOpen(): String? = runCatching { storage.loadApp(LAST_KEY) }.getOrNull()?.takeIf { get(it) != null }

    suspend fun setLastOpen(id: String) = storage.saveApp(LAST_KEY, id)

    companion object {
        const val LIST_KEY = "providers"
        const val LAST_KEY = "lastProvider"
        private val VALID = Regex("p\\d+")
    }
}
