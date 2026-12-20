// KeystoreLoginStore's logic with a stand-in for the Android Keystore: real AES-GCM with a key
// held in memory (the Keystore itself does not exist on the PC, so that path is not tested
// here). Made-up logins only.
package app.iptviewer.core.platform

import app.iptviewer.core.Login
import java.io.File
import java.nio.file.Files
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class KeystoreLoginStoreTest {
    private val dir: File = Files.createTempDirectory("iptviewer-logins").toFile()

    @After
    fun cleanUp() {
        dir.deleteRecursively()
    }

    /** AES-GCM with a key in memory: what the Keystore does, without the Keystore. */
    private class MemoryCipher(val key: SecretKey = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()) : LoginCipher {
        override fun encrypt(plain: ByteArray): ByteArray {
            val iv = ByteArray(12).also { SecureRandom().nextBytes(it) }
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(128, iv))
            return iv + c.doFinal(plain)
        }

        override fun decrypt(sealed: ByteArray): ByteArray {
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, 12))
            return c.doFinal(sealed, 12, sealed.size - 12)
        }
    }

    private class BrokenCipher : LoginCipher {
        override fun encrypt(plain: ByteArray): ByteArray = throw IllegalStateException("keystore says no")
        override fun decrypt(sealed: ByteArray): ByteArray = throw IllegalStateException("keystore says no")
    }

    private fun store(cipher: LoginCipher = MemoryCipher()) = KeystoreLoginStore(dir, cipher, LoginStore.Kind.KEYSTORE)

    private val one = Login("http://made-up.example:8080", "madeUpUser", "madeUpPass")
    private val two = Login("http://other.example", "someone", "p@ss wörd عربي")

    @Test
    fun several_providers_round_trip() = runBlocking {
        val cipher = MemoryCipher()
        val s = store(cipher)
        s.save("p1", one)
        s.save("p2", two)
        assertEquals(one, s.load("p1"))
        assertEquals(two, s.load("p2"))
        assertNull(s.load("p3"))
        // the app started again with the same key
        assertEquals(two, store(cipher).load("p2"))
        assertEquals(LoginStore.Kind.KEYSTORE, s.kind)
    }

    @Test
    fun files_hold_no_login_in_plain_text() = runBlocking {
        store().save("p1", one)
        val all = dir.walkTopDown().filter { it.isFile }.toList()
        assertEquals(1, all.size)
        val raw = all.single().readBytes().toString(Charsets.ISO_8859_1)
        for (word in listOf("madeUpUser", "madeUpPass", "made-up.example")) assertFalse(word, raw.contains(word))
        assertFalse(all.single().name.contains("madeUp"))
    }

    @Test
    fun an_empty_password_keeps_the_saved_one() = runBlocking {
        val s = store()
        s.save("p1", one)
        s.save("p1", one.copy(server = "http://moved.example", password = ""))
        assertEquals(one.copy(server = "http://moved.example"), s.load("p1"))
        // with nothing saved, an empty password stays empty
        s.save("p9", one.copy(password = ""))
        assertEquals("", s.load("p9")!!.password)
        // a new password replaces it
        s.save("p1", one.copy(password = "newPass"))
        assertEquals("newPass", s.load("p1")!!.password)
    }

    @Test
    fun remove() = runBlocking {
        val s = store()
        s.save("p1", one)
        s.save("p2", two)
        s.remove("p1")
        s.remove("never-saved")
        assertNull(s.load("p1"))
        assertEquals(two, s.load("p2"))
    }

    @Test
    fun a_lost_key_means_signed_out_not_a_crash() = runBlocking {
        store(MemoryCipher()).save("p1", one)
        // a reset or a restored phone: a different key
        val after = store(MemoryCipher())
        assertNull(after.load("p1"))
        assertTrue("the unreadable file is removed", dir.listFiles()!!.isEmpty())
        // signing in again works
        after.save("p1", one)
        assertEquals(one, after.load("p1"))
        // a Keystore that refuses everything also only signs out
        assertNull(store(BrokenCipher()).load("p1"))
    }

    @Test
    fun a_broken_file_means_signed_out() = runBlocking {
        val s = store()
        s.save("p1", one)
        val f = dir.listFiles()!!.single()
        f.writeBytes(f.readBytes().copyOf(10))
        assertNull(s.load("p1"))
        File(dir, "x.login").writeText("not ours")
        assertNull(s.load("x"))
    }

    @Test
    fun a_keystore_that_cannot_seal_fails_with_storage_and_no_login() = runBlocking {
        try {
            store(BrokenCipher()).save("p1", one)
            fail("expected a PlatformException")
        } catch (e: PlatformException) {
            assertEquals(PlatformException.Kind.STORAGE, e.kind)
            assertFalse(e.message!!.contains("madeUp"))
        }
    }

    @Test
    fun the_login_never_shows_in_its_text() {
        assertFalse(one.toString().contains("madeUp"))
    }
}
