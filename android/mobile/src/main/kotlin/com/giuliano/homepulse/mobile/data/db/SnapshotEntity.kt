package com.giuliano.homepulse.mobile.data.db

import androidx.room.Entity
import androidx.room.PrimaryKey

/** Single row cache: the latest snapshot plus the latest history window that was fetched. */
@Entity(tableName = "snapshot_cache")
data class SnapshotEntity(
    @PrimaryKey val id: Int = SINGLE_ROW_ID,
    val snapshotJson: String,
    val historyJson: String? = null,
    val fetchedAtEpoch: Long,
) {
    companion object {
        const val SINGLE_ROW_ID = 1
    }
}
