package com.giuliano.homepulse.mobile.data

import android.content.Context
import android.util.Log
import androidx.glance.appwidget.updateAll
import com.giuliano.homepulse.mobile.data.db.SnapshotDao
import com.giuliano.homepulse.mobile.data.db.SnapshotEntity
import com.giuliano.homepulse.mobile.wear.WearDataLayerBridge
import com.giuliano.homepulse.mobile.widget.HomePulseWidget
import com.giuliano.homepulse.shared.ActionResponse
import com.giuliano.homepulse.shared.AlertsResponse
import com.giuliano.homepulse.shared.HistoryResponse
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.QuickAction
import com.giuliano.homepulse.shared.SnapshotResponse
import com.giuliano.homepulse.shared.SnoozeResponse
import com.giuliano.homepulse.shared.toWearPayload
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Coordinates the API, the offline cache, the settings, the watch and the home screen widget. */
class HomePulseRepository(
    private val context: Context,
    val settings: SecureSettingsStore,
    private val api: HomePulseApiClient,
    private val dao: SnapshotDao,
    private val wearBridge: WearDataLayerBridge,
) {
    private val cacheMutex = Mutex()

    val cached: Flow<CachedSnapshot?> = dao.observeLatest().map { it?.toCached() }

    /** Fetches a new snapshot, then mirrors it to the cache, the watch and the widget. */
    suspend fun refresh(): SnapshotResponse {
        val snapshot = try {
            api.snapshot()
        } catch (e: ApiException) {
            updateWidget()
            throw e
        }
        val now = nowEpochSecs()
        cacheMutex.withLock {
            dao.upsert(
                SnapshotEntity(
                    snapshotJson = HomePulseJson.encodeToString(SnapshotResponse.serializer(), snapshot),
                    historyJson = dao.latest()?.historyJson,
                    fetchedAtEpoch = now,
                ),
            )
        }
        settings.lastSuccessEpoch = now
        settings.mockHint = snapshot.mockMode
        wearBridge.publishSnapshot(snapshot.toWearPayload())
        updateWidget()
        return snapshot
    }

    /** Sends the cached snapshot to the watch again, e.g. while the server is unreachable. */
    suspend fun republishCachedSnapshot() {
        val cachedSnapshot = dao.latest()?.toCached() ?: return
        wearBridge.publishSnapshot(cachedSnapshot.snapshot.toWearPayload())
    }

    suspend fun history(window: String): HistoryResponse {
        val history = api.history(window)
        cacheMutex.withLock {
            dao.latest()?.let { entity ->
                dao.upsert(
                    entity.copy(
                        historyJson = HomePulseJson.encodeToString(HistoryResponse.serializer(), history),
                    ),
                )
            }
        }
        return history
    }

    suspend fun alerts(): AlertsResponse = api.alerts()

    suspend fun actions(): List<QuickAction> = api.actions().actions

    suspend fun snooze(alertId: String, duration: String): SnoozeResponse = api.snooze(alertId, duration)

    suspend fun runAction(actionId: String, nonce: String, source: String): ActionResponse =
        api.runAction(actionId, nonce, source)

    /** Persists the connection settings. Switching servers drops the previous server's data. */
    suspend fun saveSettings(config: ApiConfig) {
        val serverChanged = settings.serverUrl != config.baseUrl.trim()
        settings.serverUrl = config.baseUrl
        settings.readToken = config.readToken
        settings.actionToken = config.actionToken
        if (serverChanged) {
            settings.lastSuccessEpoch = 0
            settings.mockHint = false
            cacheMutex.withLock { dao.clear() }
            updateWidget()
        }
    }

    suspend fun connectedWatches(): List<String>? = wearBridge.connectedWatches()

    suspend fun updateWidget() {
        try {
            HomePulseWidget().updateAll(context)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w("HomePulseRepository", "Widget update failed", e)
        }
    }

    private fun nowEpochSecs(): Long = System.currentTimeMillis() / 1000
}
