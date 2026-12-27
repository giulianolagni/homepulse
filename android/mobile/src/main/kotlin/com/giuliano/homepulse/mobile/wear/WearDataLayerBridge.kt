package com.giuliano.homepulse.mobile.wear

import android.content.Context
import android.util.Log
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.WearActionResult
import com.giuliano.homepulse.shared.WearContract
import com.giuliano.homepulse.shared.WearSnapshotPayload
import com.google.android.gms.wearable.PutDataMapRequest
import com.google.android.gms.wearable.Wearable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.tasks.await

/** Phone side of the Wearable Data Layer. Every call is best effort: there may be no watch. */
class WearDataLayerBridge(context: Context) {

    private val appContext = context.applicationContext

    suspend fun publishSnapshot(payload: WearSnapshotPayload) {
        attempt("publish snapshot") {
            val request = PutDataMapRequest.create(WearContract.PATH_SNAPSHOT).apply {
                dataMap.putString(
                    WearContract.KEY_PAYLOAD,
                    HomePulseJson.encodeToString(WearSnapshotPayload.serializer(), payload),
                )
                dataMap.putLong(WearContract.KEY_SENT_AT, System.currentTimeMillis())
            }.asPutDataRequest().setUrgent()
            Wearable.getDataClient(appContext).putDataItem(request).await()
        }
    }

    suspend fun sendActionResult(nodeId: String, result: WearActionResult) {
        attempt("send action result") {
            val data = HomePulseJson.encodeToString(WearActionResult.serializer(), result)
                .encodeToByteArray()
            Wearable.getMessageClient(appContext)
                .sendMessage(nodeId, WearContract.PATH_ACTION_RESULT, data)
                .await()
        }
    }

    /** Names of the connected watches, or null if the Wearable API is not available. */
    suspend fun connectedWatches(): List<String>? =
        attempt("query watches") {
            Wearable.getNodeClient(appContext).connectedNodes.await().map { it.displayName }
        }

    private inline fun <T> attempt(what: String, block: () -> T): T? =
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w("WearDataLayerBridge", "Could not $what", e)
            null
        }
}
