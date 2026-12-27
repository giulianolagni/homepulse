package com.giuliano.homepulse.mobile.data.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

@Dao
interface SnapshotDao {
    @Query("SELECT * FROM snapshot_cache WHERE id = 1")
    suspend fun latest(): SnapshotEntity?

    @Query("SELECT * FROM snapshot_cache WHERE id = 1")
    fun observeLatest(): Flow<SnapshotEntity?>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(entity: SnapshotEntity)

    @Query("DELETE FROM snapshot_cache")
    suspend fun clear()
}
