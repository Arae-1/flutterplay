// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.AtomicFile
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import local.arae.flutterplay.core.ForeignSecretStore
import local.arae.flutterplay.core.SecretFailure

/**
 * The secret store of the core (ANDROID_ARCHITECTURE.md, section 7.3).
 *
 * One AES-256 key lives in the Android Keystore. It cannot leave the Keystore, and it needs no user authentication.
 * The key is in the StrongBox when the device has one, and in the trusted environment otherwise.
 * Each secret is encrypted with AES-GCM. The Keystore makes a new random IV for each encryption.
 * The file of a secret holds the IV and the cipher text. The name of the secret is authenticated data, so a file that
 * belongs to another name does not decrypt.
 * The files are in [directory], which shall be a folder that the system does not back up (`noBackupFilesDir`).
 */
class KeystoreSecretStore(
    private val directory: File,
    private val keyAlias: String = DEFAULT_ALIAS,
) : ForeignSecretStore {
    private val keyLock = Any()

    override suspend fun get(key: String): String? = withContext(Dispatchers.IO) {
        guarded { read(key) }
    }

    override suspend fun put(key: String, secret: String) = withContext(Dispatchers.IO) {
        guarded { write(key, secret) }
    }

    override suspend fun delete(key: String) = withContext(Dispatchers.IO) {
        guarded { file(key).delete() }
    }

    private fun read(key: String): String? {
        val file = file(key)
        if (!file.baseFile.exists()) return null
        // The key is gone (the data of the app was restored without the Keystore): the secret cannot be read.
        val secretKey = existingKey() ?: return null
        val bytes = file.readFully()
        val ivLength = if (bytes.isEmpty()) 0 else bytes[0].toInt() and 0xFF
        if (ivLength == 0 || bytes.size <= 1 + ivLength) throw IOException("The file of the secret is damaged")
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, secretKey, GCMParameterSpec(TAG_BITS, bytes, 1, ivLength))
        cipher.updateAAD(key.toByteArray())
        return String(cipher.doFinal(bytes, 1 + ivLength, bytes.size - 1 - ivLength))
    }

    private fun write(key: String, secret: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(key.toByteArray())
        val iv = cipher.iv
        val encrypted = cipher.doFinal(secret.toByteArray())
        directory.mkdirs()
        val file = file(key)
        val stream = file.startWrite()
        try {
            stream.write(iv.size)
            stream.write(iv)
            stream.write(encrypted)
            file.finishWrite(stream)
        } catch (error: IOException) {
            file.failWrite(stream)
            throw error
        }
    }

    private fun file(key: String): AtomicFile {
        val name = Base64.getUrlEncoder().withoutPadding().encodeToString(key.toByteArray())
        return AtomicFile(File(directory, "$name.secret"))
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(PROVIDER).apply { load(null) }

    private fun existingKey(): SecretKey? = synchronized(keyLock) { keyStore().getKey(keyAlias, null) as SecretKey? }

    private fun key(): SecretKey = synchronized(keyLock) { existingKey() ?: generateKey() }

    private fun generateKey(): SecretKey {
        fun spec(strongBox: Boolean) = KeyGenParameterSpec.Builder(
            keyAlias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(KEY_BITS)
            .setIsStrongBoxBacked(strongBox)
            .build()

        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        return try {
            generator.init(spec(strongBox = true))
            generator.generateKey()
        } catch (_: StrongBoxUnavailableException) {
            // The device has no StrongBox (the documentation of the Keystore says to generate the key again without it).
            generator.init(spec(strongBox = false))
            generator.generateKey()
        }
    }

    /** The core shows the failure as a code. The message has the class of the cause and no secret. */
    private inline fun <T> guarded(block: () -> T): T = try {
        block()
    } catch (error: GeneralSecurityException) {
        throw SecretFailure.Failed(error.javaClass.simpleName)
    } catch (error: IOException) {
        throw SecretFailure.Failed(error.javaClass.simpleName)
    }

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val DEFAULT_ALIAS = "flutterplay.secret_store"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val KEY_BITS = 256
        const val TAG_BITS = 128
    }
}
