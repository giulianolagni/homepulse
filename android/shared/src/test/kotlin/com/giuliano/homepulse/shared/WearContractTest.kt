package com.giuliano.homepulse.shared

import kotlinx.serialization.encodeToString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WearContractTest {

    private val snapshot = SnapshotResponse(
        hostName = "homelab",
        overallSeverity = Severity.CRITICAL,
        updatedAtEpoch = 100,
        host = HostMetrics(cpuPct = 10.0, ramPct = 20.0),
        thermal = ThermalMetrics(available = true, maxTempC = 55.0),
        storage = StorageMetrics(maxDiskPct = 70.0),
        docker = DockerMetrics(available = true, running = 4, stopped = 2),
        probes = ProbesMetrics(tailscaleOnline = true),
        activeAlerts = listOf(
            AlertItem(id = "w", severity = Severity.WARNING, message = "x".repeat(500)),
            AlertItem(id = "c", severity = Severity.CRITICAL),
            AlertItem(id = "r", severity = Severity.CRITICAL, resolvedAtEpoch = 90),
        ),
        quickActions = listOf(QuickAction(id = "restart:web")),
    )

    @Test
    fun mapsSnapshotToCompactPayload() {
        val payload = snapshot.toWearPayload()

        assertEquals("homelab", payload.hostName)
        assertEquals(55.0, payload.tempC!!, 0.0)
        assertTrue(payload.tempAvailable)
        assertEquals(70.0, payload.diskPct, 0.0)
        assertEquals(4, payload.containersUp)
        assertEquals(2, payload.containersDown)
        assertEquals(listOf("c", "w"), payload.activeAlerts.map { it.id })
        assertEquals(WearContract.MAX_WEAR_MESSAGE_LENGTH, payload.activeAlerts.last().message.length)
        assertEquals(1, payload.quickActions.size)
        assertEquals(100L, payload.updatedAtEpoch)
    }

    @Test
    fun hidesTemperatureWhenThermalIsUnavailable() {
        val payload = snapshot
            .copy(thermal = ThermalMetrics(available = false, maxTempC = 0.0))
            .toWearPayload()

        assertNull(payload.tempC)
        assertFalse(payload.tempAvailable)
    }

    @Test
    fun payloadUsesContractNamesAndNoSecrets() {
        val json = HomePulseJson.encodeToString(snapshot.toWearPayload())

        listOf(
            "overall_severity", "host_name", "cpu_pct", "ram_pct", "temp_c", "temp_available",
            "disk_pct", "containers_up", "containers_down", "tailscale_online", "active_alerts",
            "quick_actions", "updated_at_epoch",
        ).forEach { key -> assertTrue("missing $key", json.contains("\"$key\"")) }
        assertFalse(json.contains("token", ignoreCase = true))
    }

    @Test
    fun watchRequestsUseCamelCaseNames() {
        assertEquals(
            """{"actionId":"a","target":"t","nonce":"n"}""",
            HomePulseJson.encodeToString(WearActionRequest("a", "t", "n")),
        )
        assertEquals(
            """{"alertId":"a","duration":"1h"}""",
            HomePulseJson.encodeToString(WearSnoozeRequest("a", "1h")),
        )
        assertEquals(
            """{"nonce":"n","ok":false,"message":"erro"}""",
            HomePulseJson.encodeToString(WearActionResult("n", false, "erro")),
        )
    }

    @Test
    fun pathsMatchContract() {
        assertEquals("/homepulse/snapshot", WearContract.PATH_SNAPSHOT)
        assertEquals("/homepulse/request_sync", WearContract.PATH_REQUEST_SYNC)
        assertEquals("/homepulse/action_request", WearContract.PATH_ACTION_REQUEST)
        assertEquals("/homepulse/action_result", WearContract.PATH_ACTION_RESULT)
        assertEquals("/homepulse/snooze_alert", WearContract.PATH_SNOOZE_ALERT)
        assertEquals("payload", WearContract.KEY_PAYLOAD)
    }
}
