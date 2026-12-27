package com.giuliano.homepulse.wear.sync

import android.content.ComponentName
import android.util.Log
import androidx.wear.tiles.TileService
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.WearActionResult
import com.giuliano.homepulse.shared.WearContract
import com.giuliano.homepulse.wear.complication.HomePulseComplicationService
import com.giuliano.homepulse.wear.data.WearCacheStore
import com.giuliano.homepulse.wear.data.WearEvents
import com.giuliano.homepulse.wear.tile.HomePulseTileService
import com.google.android.gms.wearable.DataEvent
import com.google.android.gms.wearable.DataEventBuffer
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.WearableListenerService
import kotlinx.serialization.SerializationException

/** Receives snapshots and action results from the phone. */
class WearDataListenerService : WearableListenerService() {

    override fun onDataChanged(dataEvents: DataEventBuffer) {
        dataEvents.forEach { event ->
            val item = event.dataItem
            if (event.type != DataEvent.TYPE_CHANGED || item.uri.path != WearContract.PATH_SNAPSHOT) {
                return@forEach
            }
            val json = DataMapItem.fromDataItem(item).dataMap.getString(WearContract.KEY_PAYLOAD)
            if (json != null && WearCacheStore(this).save(json)) refreshSurfaces()
        }
    }

    override fun onMessageReceived(messageEvent: MessageEvent) {
        if (messageEvent.path != WearContract.PATH_ACTION_RESULT) return
        try {
            WearEvents.publish(
                HomePulseJson.decodeFromString(
                    WearActionResult.serializer(),
                    messageEvent.data.decodeToString(),
                ),
            )
        } catch (e: SerializationException) {
            Log.w("WearDataListener", "Malformed action result", e)
        }
    }

    private fun refreshSurfaces() {
        TileService.getUpdater(this).requestUpdate(HomePulseTileService::class.java)
        ComplicationDataSourceUpdateRequester
            .create(this, ComponentName(this, HomePulseComplicationService::class.java))
            .requestUpdateAll()
    }
}
