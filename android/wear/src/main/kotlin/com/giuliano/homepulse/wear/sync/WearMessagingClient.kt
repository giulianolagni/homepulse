package com.giuliano.homepulse.wear.sync

import android.content.Context
import android.net.Uri
import android.util.Log
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.WearActionRequest
import com.giuliano.homepulse.shared.WearContract
import com.giuliano.homepulse.shared.WearSnoozeRequest
import com.giuliano.homepulse.wear.data.WearCacheStore
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.PutDataRequest
import com.google.android.gms.wearable.Wearable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.tasks.await

/** Watch to phone requests. The watch never talks to the server itself. */
class WearMessagingClient(context: Context) {

    private val appContext = context.applicationContext

    suspend fun requestSync(): Boolean = send(WearContract.PATH_REQUEST_SYNC, ByteArray(0))

    /** For callers without a coroutine scope that outlives them, such as the tile. */
    fun requestSyncInBackground() {
        backgroundScope.launch { requestSync() }
    }

    suspend fun requestAction(request: WearActionRequest): Boolean = send(
        WearContract.PATH_ACTION_REQUEST,
        HomePulseJson.encodeToString(WearActionRequest.serializer(), request).encodeToByteArray(),
    )

    suspend fun snooze(request: WearSnoozeRequest): Boolean = send(
        WearContract.PATH_SNOOZE_ALERT,
        HomePulseJson.encodeToString(WearSnoozeRequest.serializer(), request).encodeToByteArray(),
    )

    /** Reads the last published snapshot, e.g. right after installing the watch app. */
    suspend fun hydrateCache() {
        attempt("read the snapshot") {
            val uri = Uri.Builder()
                .scheme(PutDataRequest.WEAR_URI_SCHEME)
                .path(WearContract.PATH_SNAPSHOT)
                .build()
            val items = Wearable.getDataClient(appContext).getDataItems(uri).await()
            try {
                items.forEach { item ->
                    DataMapItem.fromDataItem(item).dataMap.getString(WearContract.KEY_PAYLOAD)
                        ?.let { WearCacheStore(appContext).save(it) }
                }
            } finally {
                items.release()
            }
        }
    }

    private suspend fun send(path: String, data: ByteArray): Boolean =
        attempt("send $path") {
            val nodes = Wearable.getNodeClient(appContext).connectedNodes.await()
            // A single recipient, so that an action can never run twice.
            val phone = nodes.firstOrNull { it.isNearby } ?: nodes.firstOrNull()
            if (phone == null) {
                false
            } else {
                Wearable.getMessageClient(appContext).sendMessage(phone.id, path, data).await()
                true
            }
        } ?: false

    private inline fun <T> attempt(what: String, block: () -> T): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w("WearMessagingClient", "Could not $what", e)
            null
        }

    private companion object {
        val backgroundScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    }
}
