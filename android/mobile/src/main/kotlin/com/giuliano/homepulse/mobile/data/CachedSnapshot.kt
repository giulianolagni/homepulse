package com.giuliano.homepulse.mobile.data

import com.giuliano.homepulse.mobile.data.db.SnapshotEntity
import com.giuliano.homepulse.shared.HistoryResponse
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.SnapshotResponse
import kotlinx.serialization.SerializationException

/** Decoded content of the offline cache. */
data class CachedSnapshot(
    val snapshot: SnapshotResponse,
    val history: HistoryResponse?,
    val fetchedAtEpoch: Long,
)

/** Null when the cached JSON no longer matches the current models. */
fun SnapshotEntity.toCached(): CachedSnapshot? =
    try {
        CachedSnapshot(
            snapshot = HomePulseJson.decodeFromString(SnapshotResponse.serializer(), snapshotJson),
            history = historyJson?.let {
                HomePulseJson.decodeFromString(HistoryResponse.serializer(), it)
            },
            fetchedAtEpoch = fetchedAtEpoch,
        )
    } catch (e: SerializationException) {
        null
    }
