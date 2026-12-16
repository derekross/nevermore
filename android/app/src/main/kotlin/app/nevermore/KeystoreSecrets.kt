package app.nevermore

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import uniffi.nm_mobile.MobileException
import uniffi.nm_mobile.SecretStore
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Nevermore's secrets (the database key, signer connections, wallet links).
 * Each is encrypted with a key that lives in the Android Keystore and never
 * leaves it; only the ciphertext is written to the app's private storage.
 */
class KeystoreSecrets(context: Context) : SecretStore {
    private val file = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(spec)
            generateKey()
        }
    }

    // Errors carry a fixed message: an exception's own text could quote data.
    private fun <T> guarded(what: String, block: () -> T): T =
        try {
            block()
        } catch (e: Exception) {
            throw MobileException.Failed("the Android Keystore could not $what a secret")
        }

    override fun `get`(name: String): ByteArray? = guarded("read") {
        val saved = file.getString(name, null) ?: return@guarded null
        val bytes = Base64.decode(saved, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(AES_GCM)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, IV))
        cipher.updateAAD(name.toByteArray())
        cipher.doFinal(bytes, IV, bytes.size - IV)
    }

    override fun `set`(name: String, `value`: ByteArray) = guarded("save") {
        val cipher = Cipher.getInstance(AES_GCM)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        // The name is bound in, so one secret can't be swapped for another.
        cipher.updateAAD(name.toByteArray())
        val sealed = cipher.iv + cipher.doFinal(`value`)
        check(file.edit().putString(name, Base64.encodeToString(sealed, Base64.NO_WRAP)).commit())
    }

    override fun delete(name: String) = guarded("remove") {
        check(file.edit().remove(name).commit())
    }

    private companion object {
        const val ALIAS = "nevermore-secrets"
        const val AES_GCM = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
