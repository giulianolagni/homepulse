package com.giuliano.homepulse.wear.presentation

import com.giuliano.homepulse.shared.Severity
import com.giuliano.homepulse.shared.WearAlertSummary
import com.giuliano.homepulse.shared.WearSnapshotPayload
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SurfaceModelsTest {

    private val payload = WearSnapshotPayload(
        overallSeverity = Severity.CRITICAL,
        hostName = "homelab",
        cpuPct = 66.4,
        ramPct = 40.0,
        tempC = 78.0,
        tempAvailable = true,
        activeAlerts = listOf(WearAlertSummary("a"), WearAlertSummary("b")),
        updatedAtEpoch = 10_000,
    )

    @Test
    fun tileStateFromPayload() {
        val model = tileModel(payload, nowEpochSecs = 10_060)!!

        assertEquals(Severity.CRITICAL, model.severity)
        assertEquals("66%", model.cpu)
        assertEquals("40%", model.ram)
        assertEquals("78°C", model.temp)
        assertEquals(2, model.alertCount)
        assertFalse(model.stale)
    }

    @Test
    fun tileStateWithoutDataOrWithOldData() {
        assertNull(tileModel(null, nowEpochSecs = 1))
        assertTrue(tileModel(payload, nowEpochSecs = 10_000 + WEAR_STALE_SECS + 1)!!.stale)
    }

    @Test
    fun complicationState() {
        val model = complicationModel(payload)

        assertEquals("!2 78°", model.shortText)
        assertEquals(66.4f, model.cpuValue, 0.01f)
        assertEquals("66%", model.cpuText)
    }

    @Test
    fun complicationWithoutData() {
        assertEquals(ComplicationModel("--", 0f, "--"), complicationModel(null))
    }
}
