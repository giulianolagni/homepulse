package com.giuliano.homepulse.wear.data

import com.giuliano.homepulse.shared.QuickAction
import com.giuliano.homepulse.shared.Severity
import com.giuliano.homepulse.shared.WearAlertSummary
import com.giuliano.homepulse.shared.WearSnapshotPayload
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class WearCacheCodecTest {

    private val payload = WearSnapshotPayload(
        overallSeverity = Severity.WARNING,
        hostName = "homelab",
        cpuPct = 12.5,
        tempC = 50.0,
        tempAvailable = true,
        activeAlerts = listOf(WearAlertSummary(id = "a", title = "CPU", snoozedUntilEpoch = 5)),
        quickActions = listOf(QuickAction(id = "restart", label = "Reiniciar", target = "web")),
        updatedAtEpoch = 1234,
    )

    @Test
    fun roundTrip() {
        assertEquals(payload, WearCacheCodec.decode(WearCacheCodec.encode(payload)))
    }

    @Test
    fun invalidContentIsDiscarded() {
        assertNull(WearCacheCodec.decode(null))
        assertNull(WearCacheCodec.decode(""))
        assertNull(WearCacheCodec.decode("not json"))
    }

    @Test
    fun unknownFieldsAreDroppedOnReEncoding() {
        val decoded = WearCacheCodec.decode("""{"host_name":"h","read_token":"secret"}""")

        assertNotNull(decoded)
        assertFalse(WearCacheCodec.encode(decoded!!).contains("secret"))
    }
}
