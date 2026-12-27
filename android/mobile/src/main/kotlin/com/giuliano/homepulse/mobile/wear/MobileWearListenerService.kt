package com.giuliano.homepulse.mobile.wear

import android.util.Log
import com.giuliano.homepulse.mobile.HomePulseApp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.data.HomePulseRepository
import com.giuliano.homepulse.mobile.describeError
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.SNOOZE_DURATIONS
import com.giuliano.homepulse.shared.WearActionRequest
import com.giuliano.homepulse.shared.WearActionResult
import com.giuliano.homepulse.shared.WearContract
import com.giuliano.homepulse.shared.WearSnoozeRequest
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.WearableListenerService
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.SerializationException
import java.io.IOException

/**
 * Executes watch requests with the tokens stored on the phone.
 *
 * Callbacks arrive on a background thread and the service stays alive while they run,
 * so the work is done inside [runBlocking] rather than in a scope that could be cancelled.
 */
class MobileWearListenerService : WearableListenerService() {

    override fun onMessageReceived(messageEvent: MessageEvent) {
        val app = application as HomePulseApp
        runBlocking {
            withTimeoutOrNull(TIMEOUT_MS) {
                try {
                    handle(messageEvent, app.repository, WearDataLayerBridge(app))
                } catch (e: SerializationException) {
                    Log.w(TAG, "Malformed message on ${messageEvent.path}", e)
                }
            }
        }
    }

    private suspend fun handle(
        event: MessageEvent,
        repository: HomePulseRepository,
        bridge: WearDataLayerBridge,
    ) {
        when (event.path) {
            WearContract.PATH_REQUEST_SYNC -> sync(repository)

            WearContract.PATH_ACTION_REQUEST -> {
                val request = HomePulseJson.decodeFromString(
                    WearActionRequest.serializer(),
                    event.data.decodeToString(),
                )
                if (request.nonce.isBlank() || request.actionId.isBlank()) return
                val result = try {
                    // The watch's nonce is forwarded so the agent can reject replays.
                    val response = repository.runAction(request.actionId, request.nonce, "wear")
                    WearActionResult(request.nonce, response.ok, response.message)
                } catch (e: IOException) {
                    WearActionResult(request.nonce, false, describeError(e))
                }
                bridge.sendActionResult(event.sourceNodeId, result)
                sync(repository)
            }

            WearContract.PATH_SNOOZE_ALERT -> {
                val request = HomePulseJson.decodeFromString(
                    WearSnoozeRequest.serializer(),
                    event.data.decodeToString(),
                )
                if (request.duration !in SNOOZE_DURATIONS || request.alertId.isBlank()) return
                val nonce = WearContract.SNOOZE_NONCE_PREFIX + request.alertId
                val result = try {
                    val response = repository.snooze(request.alertId, request.duration)
                    WearActionResult(nonce, response.ok, getString(R.string.alert_snoozed, request.duration))
                } catch (e: IOException) {
                    WearActionResult(nonce, false, describeError(e))
                }
                bridge.sendActionResult(event.sourceNodeId, result)
                sync(repository)
            }
        }
    }

    private suspend fun sync(repository: HomePulseRepository) {
        try {
            repository.refresh()
        } catch (e: IOException) {
            Log.w(TAG, "Sync requested by the watch failed", e)
            repository.republishCachedSnapshot()
        }
    }

    private companion object {
        const val TAG = "MobileWearListener"
        const val TIMEOUT_MS = 90_000L
    }
}
