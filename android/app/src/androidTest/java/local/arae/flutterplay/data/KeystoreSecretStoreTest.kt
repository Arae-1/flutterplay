// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.KeyStore
import java.util.UUID
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.core.SecretFailure
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** The secret store on a real Android Keystore (the emulator has one). */
@RunWith(AndroidJUnit4::class)
class KeystoreSecretStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val alias = "flutterplay.test.${UUID.randomUUID()}"
    private lateinit var directory: File
    private lateinit var store: KeystoreSecretStore

    @Before
    fun setUp() {
        directory = File(context.cacheDir, "secret-test-${UUID.randomUUID()}")
        store = KeystoreSecretStore(directory, alias)
    }

    @After
    fun tearDown() {
        directory.deleteRecursively()
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(alias)
    }

    private fun secretFiles(): List<File> = directory.listFiles().orEmpty().filter { it.name.endsWith(".secret") }

    @Test
    fun aSecretComesBackAndAnotherValueReplacesIt() = runBlocking {
        assertNull(store.get("profile"))
        store.put("profile", "correct horse")
        assertEquals("correct horse", store.get("profile"))
        store.put("profile", "battery staple")
        assertEquals("battery staple", store.get("profile"))
    }

    @Test
    fun aDeletedSecretIsGoneAndDeletingTwiceIsFine() = runBlocking {
        store.put("profile", "correct horse")
        store.delete("profile")
        assertNull(store.get("profile"))
        store.delete("profile")
    }

    @Test
    fun theFileHoldsNoPlaintextAndTheNameDoesNotShowTheKey() = runBlocking {
        store.put("profile-id", "correct horse")
        val file = secretFiles().single()
        val bytes = file.readBytes()
        assertFalse(String(bytes, Charsets.ISO_8859_1).contains("correct"))
        assertFalse(file.name.contains("profile-id"))
        // IV length, 12 bytes of IV, the cipher text, and the 16 bytes of the GCM tag.
        assertEquals(1 + 12 + "correct horse".length + 16, bytes.size)
    }

    @Test
    fun theSameSecretGivesADifferentFileEachTime() = runBlocking {
        store.put("profile", "correct horse")
        val first = secretFiles().single().readBytes()
        store.put("profile", "correct horse")
        assertFalse(first.contentEquals(secretFiles().single().readBytes()))
    }

    @Test
    fun aNewStoreWithTheSameKeyReadsTheSecret() = runBlocking {
        store.put("profile", "correct horse")
        assertEquals("correct horse", KeystoreSecretStore(directory, alias).get("profile"))
    }

    @Test
    fun aChangedFileIsRefused() = runBlocking {
        store.put("profile", "correct horse")
        val file = secretFiles().single()
        val bytes = file.readBytes()
        bytes[bytes.size - 1] = (bytes[bytes.size - 1].toInt() xor 1).toByte()
        file.writeBytes(bytes)
        try {
            store.get("profile")
            fail("A changed file shall not decrypt")
        } catch (_: SecretFailure.Failed) {
        }
    }

    @Test
    fun aFileDoesNotWorkUnderAnotherName() = runBlocking {
        store.put("profile-a", "correct horse")
        val file = secretFiles().single()
        store.put("profile-b", "other")
        val target = secretFiles().first { it != file }
        file.copyTo(target, overwrite = true)
        try {
            store.get("profile-b")
            fail("The name of the secret is part of the authenticated data")
        } catch (_: SecretFailure.Failed) {
        }
    }

    @Test
    fun aLostKeyGivesNoSecret() = runBlocking {
        store.put("profile", "correct horse")
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(alias)
        assertNull(store.get("profile"))
        // A new secret works: the store makes a new key.
        store.put("profile", "battery staple")
        assertEquals("battery staple", store.get("profile"))
        assertTrue(secretFiles().isNotEmpty())
    }
}
