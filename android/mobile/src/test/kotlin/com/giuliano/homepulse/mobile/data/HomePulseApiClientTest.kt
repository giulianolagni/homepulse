package com.giuliano.homepulse.mobile.data

import kotlinx.coroutines.runBlocking
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.util.concurrent.TimeUnit

class HomePulseApiClientTest {

    private val server = MockWebServer()
    private lateinit var client: HomePulseApiClient

    @Before
    fun setUp() {
        server.start()
        val config = ApiConfig(server.url("/").toString(), "read-secret", "action-secret")
        client = HomePulseApiClient({ config })
    }

    @After
    fun tearDown() {
        server.shutdown()
    }

    private fun enqueue(body: String, code: Int = 200) {
        server.enqueue(MockResponse().setResponseCode(code).setBody(body))
    }

    private fun takeRequest(): RecordedRequest = server.takeRequest(5, TimeUnit.SECONDS)!!

    @Test
    fun healthHitsTheVersionedPath() = runBlocking {
        enqueue("""{"status":"ok","version":"0.1.0","mock_mode":true,"uptime_secs":5}""")

        assertTrue(client.health().mockMode)
        assertEquals("/api/v1/health", takeRequest().path)
    }

    @Test
    fun snapshotUsesTheReadToken() = runBlocking {
        enqueue(
            """{"schema_version":1,"host_name":"homelab","overall_severity":"warning",
               "updated_at_epoch":7,"host":{"cpu_pct":12.5}}""",
        )

        val snapshot = client.snapshot()

        assertEquals("homelab", snapshot.hostName)
        assertEquals(12.5, snapshot.host.cpuPct, 0.0)
        val request = takeRequest()
        assertEquals("GET", request.method)
        assertEquals("/api/v1/snapshot", request.path)
        assertEquals("Bearer read-secret", request.getHeader("Authorization"))
        assertNull(request.getHeader("X-Action-Nonce"))
    }

    @Test
    fun historySendsTheWindow() = runBlocking {
        enqueue("""{"window":"24h","points":[{"ts_epoch":1,"cpu_pct":3}]}""")

        val history = client.history("24h")

        assertEquals(1, history.points.size)
        assertEquals("/api/v1/history?window=24h", takeRequest().path)
    }

    @Test
    fun alertsAreParsed() = runBlocking {
        enqueue(
            """{"active":[{"id":"a1","rule_id":"cpu","severity":"critical","state":"firing",
               "title":"CPU","message":"alta","value":99,"started_at_epoch":3,
               "snoozed_until_epoch":null}],"recent":[]}""",
        )

        val alerts = client.alerts()

        assertEquals("a1", alerts.active.single().id)
        assertEquals("/api/v1/alerts", takeRequest().path)
    }

    @Test
    fun snoozePostsTheDurationWithTheActionToken() = runBlocking {
        enqueue("""{"ok":true,"alert_id":"a1","snoozed_until_epoch":1234}""")

        val response = client.snooze("a1", "1h")

        assertEquals(1234L, response.snoozedUntilEpoch)
        val request = takeRequest()
        assertEquals("POST", request.method)
        assertEquals("/api/v1/alerts/a1/snooze", request.path)
        assertEquals("Bearer action-secret", request.getHeader("Authorization"))
        assertEquals("""{"duration":"1h"}""", request.body.readUtf8())
    }

    @Test
    fun actionsAreListedWithTheReadToken() = runBlocking {
        enqueue(
            """{"actions":[{"id":"restart_media","kind":"restart_container",
               "label":"Restart Jellyfin","target":"jellyfin","cooldown_secs":60}]}""",
        )

        assertEquals("restart_media", client.actions().actions.single().id)
        assertEquals("Bearer read-secret", takeRequest().getHeader("Authorization"))
    }

    @Test
    fun runActionSendsNonceActionTokenAndSource() = runBlocking {
        enqueue(
            """{"ok":true,"action_id":"restart-web","nonce":"n-1","status":"done",
               "message":"ok","duration_ms":10}""",
        )

        val response = client.runAction("restart-web", "n-1")

        assertTrue(response.ok)
        val request = takeRequest()
        assertEquals("POST", request.method)
        assertEquals("/api/v1/actions/restart-web", request.path)
        assertEquals("Bearer action-secret", request.getHeader("Authorization"))
        assertEquals("n-1", request.getHeader("X-Action-Nonce"))
        assertEquals("""{"source":"mobile"}""", request.body.readUtf8())
    }

    @Test
    fun failedActionWithRegularBodyIsReturned() = runBlocking {
        enqueue(
            """{"ok":false,"action_id":"x","nonce":"n","status":"failed",
               "message":"docker integration is disabled","duration_ms":3}""",
            code = 502,
        )

        val response = client.runAction("x", "n", "wear")

        assertFalse(response.ok)
        assertEquals("docker integration is disabled", response.message)
    }

    @Test
    fun refusedActionKeepsTheServerReason() = runBlocking {
        listOf(403, 429).forEach { code ->
            enqueue("""{"ok":false,"error":"refused"}""", code)

            try {
                client.runAction("x", "n")
                fail("expected ApiException")
            } catch (e: ApiException) {
                assertEquals(ApiException.Reason.HTTP, e.reason)
                assertEquals(code, e.statusCode)
                assertEquals("refused", e.serverMessage)
            }
        }
    }

    @Test
    fun unauthorizedIsReported() = runBlocking {
        enqueue("", code = 401)

        try {
            client.snapshot()
            fail("expected ApiException")
        } catch (e: ApiException) {
            assertEquals(ApiException.Reason.UNAUTHORIZED, e.reason)
            assertEquals(401, e.statusCode)
        }
    }

    @Test
    fun malformedBodyIsAParseError() = runBlocking {
        enqueue("not json")

        try {
            client.alerts()
            fail("expected ApiException")
        } catch (e: ApiException) {
            assertEquals(ApiException.Reason.PARSE, e.reason)
        }
    }

    @Test
    fun invalidUrlIsReportedAndTokensAreRedacted() = runBlocking {
        val config = ApiConfig("not a url", "read-secret", "action-secret")

        try {
            HomePulseApiClient({ config }).health()
            fail("expected ApiException")
        } catch (e: ApiException) {
            assertEquals(ApiException.Reason.INVALID_URL, e.reason)
        }
        assertFalse(config.toString().contains("secret"))
    }
}
