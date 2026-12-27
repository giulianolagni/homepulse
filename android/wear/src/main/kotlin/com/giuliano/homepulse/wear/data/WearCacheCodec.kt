package com.giuliano.homepulse.wear.data

import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.WearSnapshotPayload
import kotlinx.serialization.SerializationException

object WearCacheCodec {
    fun encode(payload: WearSnapshotPayload): String =
        HomePulseJson.encodeToString(WearSnapshotPayload.serializer(), payload)

    fun decode(json: String?): WearSnapshotPayload? {
        if (json.isNullOrBlank()) return null
        return try {
            HomePulseJson.decodeFromString(WearSnapshotPayload.serializer(), json)
        } catch (e: SerializationException) {
            null
        }
    }
}
