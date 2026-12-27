package com.giuliano.homepulse.mobile

import android.app.Application
import com.giuliano.homepulse.mobile.data.HomePulseApiClient
import com.giuliano.homepulse.mobile.data.HomePulseRepository
import com.giuliano.homepulse.mobile.data.SecureSettingsStore
import com.giuliano.homepulse.mobile.data.db.AppDatabase
import com.giuliano.homepulse.mobile.sync.Notifier
import com.giuliano.homepulse.mobile.sync.SyncWorker
import com.giuliano.homepulse.mobile.wear.WearDataLayerBridge

class HomePulseApp : Application() {

    /** One repository per process, shared by the UI, the worker and the watch listener. */
    val repository: HomePulseRepository by lazy {
        val settings = SecureSettingsStore(this)
        HomePulseRepository(
            context = this,
            settings = settings,
            api = HomePulseApiClient({ settings.apiConfig() }),
            dao = AppDatabase.get(this).snapshotDao(),
            wearBridge = WearDataLayerBridge(this),
        )
    }

    override fun onCreate() {
        super.onCreate()
        Notifier(this).createChannel()
        SyncWorker.schedule(this)
    }
}
