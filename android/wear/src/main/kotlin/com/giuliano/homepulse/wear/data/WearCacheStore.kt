package com.giuliano.homepulse.wear.data

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import com.giuliano.homepulse.shared.WearSnapshotPayload
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow

/** Latest snapshot mirrored from the phone. It never holds tokens or server addresses. */
class WearCacheStore(context: Context) {

    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(FILE_NAME, Context.MODE_PRIVATE)

    fun load(): WearSnapshotPayload? = WearCacheCodec.decode(prefs.getString(KEY_PAYLOAD, null))

    /**
     * Stores a payload received from the phone. It is re-encoded so that only known fields
     * are kept. Returns false, leaving the cache untouched, when the JSON is invalid.
     */
    fun save(json: String): Boolean {
        val payload = WearCacheCodec.decode(json) ?: return false
        prefs.edit { putString(KEY_PAYLOAD, WearCacheCodec.encode(payload)) }
        return true
    }

    fun observe(): Flow<WearSnapshotPayload?> = callbackFlow {
        // SharedPreferences keeps only a weak reference: awaitClose below retains the listener.
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> trySend(load()) }
        prefs.registerOnSharedPreferenceChangeListener(listener)
        trySend(load())
        awaitClose { prefs.unregisterOnSharedPreferenceChangeListener(listener) }
    }

    private companion object {
        const val FILE_NAME = "homepulse_wear_cache"
        const val KEY_PAYLOAD = "payload"
    }
}
