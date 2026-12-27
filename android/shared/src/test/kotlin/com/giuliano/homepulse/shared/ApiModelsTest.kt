package com.giuliano.homepulse.shared

import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ApiModelsTest {

    @Test
    fun decodesHealth() {
        val health = HomePulseJson.decodeFromString<HealthResponse>(
            """{"status":"ok","version":"0.1.0","mock_mode":true,"uptime_secs":42}""",
        )

        assertEquals(HealthResponse("ok", "0.1.0", true, 42), health)
    }

    @Test
    fun decodesSnapshot() {
        val snapshot = HomePulseJson.decodeFromString<SnapshotResponse>(SNAPSHOT_JSON)

        assertEquals("homelab", snapshot.hostName)
        assertEquals(Severity.CRITICAL, snapshot.overallSeverity)
        assertEquals(23.5, snapshot.host.cpuPct, 0.0)
        assertEquals(16000.0, snapshot.host.ramTotalMb, 0.0)
        assertEquals("cpu", snapshot.thermal.sensors.single().label)
        assertEquals("/", snapshot.storage.partitions.single().mount)
        assertTrue(snapshot.docker.containers.first().isProtected)
        assertEquals(12.5, snapshot.probes.checks.single().latencyMs!!, 0.0)
        assertEquals("disk_full", snapshot.activeAlerts.first().ruleId)
        assertNull(snapshot.activeAlerts.first().snoozedUntilEpoch)
        assertNull(snapshot.activeAlerts.first().resolvedAtEpoch)
        assertEquals(60L, snapshot.quickActions.single().cooldownSecs)
    }

    @Test
    fun ignoresUnknownKeysAndToleratesUnavailableSensors() {
        val snapshot = HomePulseJson.decodeFromString<SnapshotResponse>(
            """
            {"host_name":"h","updated_at_epoch":1,"future_field":{"a":1},
             "thermal":{"available":false,"max_temp_c":null,"sensors":[]},
             "storage":{"smart_healthy":null,"smart_available":false,"smart_reallocated_sectors":null}}
            """,
        )

        assertEquals(1, snapshot.schemaVersion)
        assertFalse(snapshot.mockMode)
        assertNull(snapshot.thermal.maxTempC)
        assertNull(snapshot.storage.smartHealthy)
    }

    @Test
    fun snapshotRoundTripKeepsSnakeCaseNames() {
        val snapshot = HomePulseJson.decodeFromString<SnapshotResponse>(SNAPSHOT_JSON)
        val encoded = HomePulseJson.encodeToString(snapshot)

        assertTrue(encoded.contains("\"overall_severity\":\"critical\""))
        assertTrue(encoded.contains("\"protected\":true"))
        assertTrue(encoded.contains("\"resolved_at_epoch\":null"))
        assertEquals(snapshot, HomePulseJson.decodeFromString<SnapshotResponse>(encoded))
    }

    @Test
    fun decodesHistoryAlertsAndActions() {
        val history = HomePulseJson.decodeFromString<HistoryResponse>(
            """{"window":"1h","points":[{"ts_epoch":10,"cpu_pct":1.5,"ram_pct":2,"temp_max_c":null,
               "disk_max_pct":3,"net_rx_bps":4,"net_tx_bps":5,"containers_up":6,"containers_down":7}]}""",
        )
        val alerts = HomePulseJson.decodeFromString<AlertsResponse>(
            """{"active":[],"recent":[{"id":"a2","rule_id":"r","severity":"warning","state":"resolved",
               "title":"t","message":"m","value":1,"started_at_epoch":5,"snoozed_until_epoch":null,
               "resolved_at_epoch":9}]}""",
        )
        val actions = HomePulseJson.decodeFromString<ActionsResponse>(
            """{"actions":[{"id":"restart_media","kind":"restart_container",
               "label":"Restart Jellyfin","target":"jellyfin","cooldown_secs":60}]}""",
        )

        assertEquals(6, history.points.single().containersUp)
        assertNull(history.points.single().tempMaxC)
        assertEquals(9L, alerts.recent.single().resolvedAtEpoch)
        assertEquals("jellyfin", actions.actions.single().target)
    }

    @Test
    fun snoozeAndActionPayloads() {
        assertEquals("""{"duration":"15m"}""", HomePulseJson.encodeToString(SnoozeRequest("15m")))
        assertEquals("""{"source":"mobile"}""", HomePulseJson.encodeToString(ActionRequest()))

        val snooze = HomePulseJson.decodeFromString<SnoozeResponse>(
            """{"ok":true,"alert_id":"a1","snoozed_until_epoch":99}""",
        )
        val action = HomePulseJson.decodeFromString<ActionResponse>(
            """{"ok":true,"action_id":"x","nonce":"n","status":"done","message":"feito","duration_ms":12}""",
        )

        assertEquals(99L, snooze.snoozedUntilEpoch)
        assertEquals(12L, action.durationMs)
    }

    private companion object {
        val SNAPSHOT_JSON = """
            {
              "schema_version": 1,
              "host_name": "homelab",
              "mock_mode": true,
              "overall_severity": "critical",
              "updated_at_epoch": 1700000000,
              "host": {"cpu_pct": 23.5, "load_1m": 0.5, "load_5m": 0.4, "load_15m": 0.3,
                       "ram_pct": 48.0, "ram_used_mb": 7680, "ram_total_mb": 16000, "swap_pct": 1.0,
                       "uptime_secs": 90000, "net_rx_bps": 2048, "net_tx_bps": 1024},
              "thermal": {"available": true, "max_temp_c": 48.0,
                          "sensors": [{"label": "cpu", "temp_c": 48.0}]},
              "storage": {"max_disk_pct": 91.0,
                          "partitions": [{"mount": "/", "used_pct": 91.0, "used_gb": 91.0, "total_gb": 100.0}],
                          "smart_healthy": true, "smart_available": true, "smart_reallocated_sectors": 0},
              "docker": {"available": true, "running": 3, "stopped": 1,
                         "containers": [{"name": "db", "state": "running", "status": "Up 2 days", "protected": true}]},
              "probes": {"tailscale_online": true,
                         "checks": [{"name": "router", "kind": "tcp", "ok": true, "latency_ms": 12.5, "detail": "ok"}]},
              "active_alerts": [{"id": "a1", "rule_id": "disk_full", "severity": "critical", "state": "firing",
                                 "title": "Disco cheio", "message": "/ em 91%", "value": 91.0,
                                 "started_at_epoch": 1699999000, "snoozed_until_epoch": null}],
              "quick_actions": [{"id": "restart_media", "kind": "restart_container",
                                 "label": "Restart Jellyfin", "target": "jellyfin", "cooldown_secs": 60}]
            }
        """.trimIndent()
    }
}
