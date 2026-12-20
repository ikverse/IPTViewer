// The real LoginStore: each provider's login encrypted with AES-GCM under a key that lives in
// the Android Keystore (the key never leaves it), one file per provider in the app's
// no-backup folder, so Android's backup and phone-to-phone transfer never copy them. Make one
// with an Android Context:
//
//     val logins = KeystoreLoginStore(context)
//
// If the key is gone (a reset, a restored phone, a Keystore that lost it) or a file cannot be
// read, that provider counts as signed out: load gives null and the file is removed; nothing
// crashes. The login is never logged and never appears in an error text.
package app.iptviewer.core.platform

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import app.iptviewer.core.Login
import java.io.File
import java.io.IOException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json

/** Seals and opens a login's bytes. The Keystore on the phone; a stand-in in the PC tests. */
interface LoginCipher {
    fun encrypt(plain: ByteArray): ByteArray

    /** Throws when the bytes cannot be opened (for example the key is gone). */
    fun decrypt(sealed: ByteArray): ByteArray
}

class KeystoreLoginStore internal constructor(
    private val dir: File,
    private val cipher: LoginCipher,
    override val kind: LoginStore.Kind,
) : LoginStore {
    constructor(context: Context) : this(
        File(context.applicationContext.noBackupFilesDir, "logins"),
        KeystoreCipher(),
        LoginStore.Kind.KEYSTORE,
    )

    private val lock = Any()

    private fun file(provider: ProviderId) = File(dir, FileNames.encode(provider) + ".login")

    /**
     * Keeps [login] for [provider], replacing the one kept. An empty password keeps the
     * password already kept for that provider (an edit of the server or user name that left
     * the password field empty); with none kept, it is kept empty.
     */
    override suspend fun save(provider: ProviderId, login: Login) = withContext(Dispatchers.IO) {
        synchronized(lock) {
            val toKeep = if (login.password.isEmpty()) {
                read(provider)?.let { login.copy(password = it.password) } ?: login
            } else {
                login
            }
            val plain = JSON.encodeToString(Login.serializer(), toKeep).toByteArray(Charsets.UTF_8)
            try {
                val sealed = try {
                    cipher.encrypt(plain)
                } catch (e: Exception) {
                    throw PlatformException(PlatformException.Kind.STORAGE, "This phone could not keep the login safely.")
                }
                AtomicFiles.write(file(provider), MAGIC + sealed)
            } catch (e: IOException) {
                throw PlatformException(PlatformException.Kind.STORAGE, "Could not save on this phone: its storage may be full.")
            } finally {
                plain.fill(0)
            }
        }
    }

    override suspend fun load(provider: ProviderId): Login? = withContext(Dispatchers.IO) {
        synchronized(lock) { read(provider) }
    }

    override suspend fun remove(provider: ProviderId) = withContext(Dispatchers.IO) {
        synchronized(lock) {
            file(provider).delete()
            Unit
        }
    }

    /** The kept login, or null; a file that cannot be opened is removed (signed out). */
    private fun read(provider: ProviderId): Login? {
        val f = file(provider)
        if (!f.isFile) return null
        var plain: ByteArray? = null
        return try {
            val bytes = f.readBytes()
            if (bytes.size <= MAGIC.size || !bytes.copyOfRange(0, MAGIC.size).contentEquals(MAGIC)) throw IOException("unknown file")
            plain = cipher.decrypt(bytes.copyOfRange(MAGIC.size, bytes.size))
            JSON.decodeFromString(Login.serializer(), plain.toString(Charsets.UTF_8))
        } catch (e: Exception) {
            // the key is gone or the file is broken: this provider is signed out
            f.delete()
            null
        } finally {
            plain?.fill(0)
        }
    }

    private companion object {
        val MAGIC = "IPVL1".toByteArray(Charsets.US_ASCII)
        val JSON = Json { ignoreUnknownKeys = true }
    }
}

/** AES-256-GCM with a key that is made in, and never leaves, the Android Keystore. */
internal class KeystoreCipher(private val alias: String = "iptviewer.logins") : LoginCipher {
    private fun keyStore() = KeyStore.getInstance(STORE).apply { load(null) }

    private fun existingKey(): SecretKey? = keyStore().getKey(alias, null) as? SecretKey

    private fun newKey(): SecretKey {
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE)
        gen.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    override fun encrypt(plain: ByteArray): ByteArray {
        val sealed = try {
            seal(existingKey() ?: newKey(), plain)
        } catch (e: Exception) {
            // a key the Keystore no longer accepts: make a new one (logins sealed with the old
            // one are then unreadable, which counts as signed out)
            runCatching { keyStore().deleteEntry(alias) }
            seal(newKey(), plain)
        }
        return sealed
    }

    private fun seal(key: SecretKey, plain: ByteArray): ByteArray {
        val c = Cipher.getInstance(TRANSFORMATION)
        c.init(Cipher.ENCRYPT_MODE, key) // the Keystore picks a fresh random IV
        val iv = c.iv
        val body = c.doFinal(plain)
        return byteArrayOf(iv.size.toByte()) + iv + body
    }

    override fun decrypt(sealed: ByteArray): ByteArray {
        val key = existingKey() ?: throw IllegalStateException("no key")
        val ivLen = sealed[0].toInt() and 0xFF
        require(ivLen in 12..16 && sealed.size > 1 + ivLen)
        val c = Cipher.getInstance(TRANSFORMATION)
        c.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 1, ivLen))
        return c.doFinal(sealed, 1 + ivLen, sealed.size - 1 - ivLen)
    }

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}
