package com.giuliano.homepulse.mobile.data

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import androidx.core.content.edit
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import java.util.concurrent.ConcurrentHashMap

/**
 * Server URL, tokens and sync metadata, encrypted with an Android Keystore AES256-GCM key.
 *
 * If the Keystore is unusable the values are kept in memory only: secrets are never
 * written in plain text. Tokens stay on the phone and are never sent to the watch.
 */
class SecureSettingsStore(context: Context) {

    private val prefs: SharedPreferences? = openEncrypted(context.applicationContext)
    private val volatileValues = ConcurrentHashMap<String, String>()

    /** False when settings will be lost as soon as the process dies. */
    val isPersistent: Boolean get() = prefs != null

    var serverUrl: String
        get() = read(KEY_SERVER_URL)
        set(value) = write(KEY_SERVER_URL, value.trim())

    var readToken: String
        get() = read(KEY_READ_TOKEN)
        set(value) = write(KEY_READ_TOKEN, value.trim())

    var actionToken: String
        get() = read(KEY_ACTION_TOKEN)
        set(value) = write(KEY_ACTION_TOKEN, value.trim())

    var lastSuccessEpoch: Long
        get() = read(KEY_LAST_SUCCESS).toLongOrNull() ?: 0L
        set(value) = write(KEY_LAST_SUCCESS, value.toString())

    var mockHint: Boolean
        get() = read(KEY_MOCK_HINT).toBoolean()
        set(value) = write(KEY_MOCK_HINT, value.toString())

    val isConfigured: Boolean get() = serverUrl.isNotBlank()

    fun apiConfig(): ApiConfig = ApiConfig(serverUrl, readToken, actionToken)

    private fun read(key: String): String {
        val encrypted = prefs ?: return volatileValues[key].orEmpty()
        return try {
            encrypted.getString(key, null).orEmpty()
        } catch (e: Exception) {
            Log.w(TAG, "Could not decrypt a setting", e)
            ""
        }
    }

    private fun write(key: String, value: String) {
        val encrypted = prefs
        if (encrypted == null) {
            volatileValues[key] = value
            return
        }
        try {
            encrypted.edit { putString(key, value) }
        } catch (e: Exception) {
            Log.w(TAG, "Could not encrypt a setting", e)
        }
    }

    private fun openEncrypted(context: Context): SharedPreferences? =
        try {
            createEncrypted(context)
        } catch (first: Exception) {
            // Typically a key that no longer matches the file: start over with an empty one.
            Log.w(TAG, "Encrypted settings unreadable, recreating", first)
            try {
                context.deleteSharedPreferences(FILE_NAME)
                createEncrypted(context)
            } catch (second: Exception) {
                Log.e(TAG, "Android Keystore unavailable, settings will not be saved", second)
                null
            }
        }

    private fun createEncrypted(context: Context): SharedPreferences {
        val masterKey = MasterKey.Builder(context)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()
        return EncryptedSharedPreferences.create(
            context,
            FILE_NAME,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }

    private companion object {
        const val TAG = "SecureSettingsStore"
        const val FILE_NAME = "homepulse_secure_settings"
        const val KEY_SERVER_URL = "serverUrl"
        const val KEY_READ_TOKEN = "readToken"
        const val KEY_ACTION_TOKEN = "actionToken"
        const val KEY_LAST_SUCCESS = "lastSuccessEpoch"
        const val KEY_MOCK_HINT = "mockHint"
    }
}
