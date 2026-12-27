package com.giuliano.homepulse.mobile.data

import com.giuliano.homepulse.shared.ActionRequest
import com.giuliano.homepulse.shared.ActionResponse
import com.giuliano.homepulse.shared.ActionsResponse
import com.giuliano.homepulse.shared.AlertsResponse
import com.giuliano.homepulse.shared.HealthResponse
import com.giuliano.homepulse.shared.HistoryResponse
import com.giuliano.homepulse.shared.HomePulseJson
import com.giuliano.homepulse.shared.SnapshotResponse
import com.giuliano.homepulse.shared.SnoozeRequest
import com.giuliano.homepulse.shared.SnoozeResponse
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.TimeUnit

/** Connection settings. [toString] redacts the tokens so they can never leak through logs. */
data class ApiConfig(
    val baseUrl: String = "",
    val readToken: String = "",
    val actionToken: String = "",
) {
    override fun toString(): String = "ApiConfig(baseUrl=$baseUrl, tokens=<redacted>)"
}

class ApiException(
    val reason: Reason,
    val statusCode: Int? = null,
    cause: Throwable? = null,
    /** The `error` text of the agent's `{"ok":false,"error":"..."}` body, if any. */
    val serverMessage: String? = null,
) : IOException("HomePulse API error: $reason${statusCode?.let { " (HTTP $it)" }.orEmpty()}", cause) {
    enum class Reason { INVALID_URL, INVALID_TOKEN, UNAUTHORIZED, HTTP, NETWORK, PARSE }
}

@Serializable
private data class ErrorBody(val error: String)

/**
 * HomePulse API v1 client. Read endpoints use the read token; every mutating (POST)
 * endpoint uses the action token.
 */
class HomePulseApiClient(
    private val configProvider: () -> ApiConfig,
    baseClient: OkHttpClient = defaultHttpClient(),
) {
    private val readClient = baseClient

    // Actions may take a while (e.g. a container restart) and must never be silently replayed.
    private val writeClient = baseClient.newBuilder()
        .readTimeout(ACTION_TIMEOUT_SECS, TimeUnit.SECONDS)
        .callTimeout(ACTION_TIMEOUT_SECS, TimeUnit.SECONDS)
        .retryOnConnectionFailure(false)
        .build()

    suspend fun health(): HealthResponse =
        get(HealthResponse.serializer(), listOf("health"))

    suspend fun snapshot(): SnapshotResponse =
        get(SnapshotResponse.serializer(), listOf("snapshot"))

    suspend fun history(window: String): HistoryResponse =
        get(HistoryResponse.serializer(), listOf("history"), mapOf("window" to window))

    suspend fun alerts(): AlertsResponse =
        get(AlertsResponse.serializer(), listOf("alerts"))

    suspend fun actions(): ActionsResponse =
        get(ActionsResponse.serializer(), listOf("actions"))

    suspend fun snooze(alertId: String, duration: String): SnoozeResponse = withContext(Dispatchers.IO) {
        val config = configProvider()
        val request = request(config, listOf("alerts", alertId, "snooze"), config.actionToken)
            .post(jsonBody(SnoozeRequest.serializer(), SnoozeRequest(duration)))
            .build()
        execute(writeClient, request, SnoozeResponse.serializer())
    }

    suspend fun runAction(
        actionId: String,
        nonce: String,
        source: String = "mobile",
    ): ActionResponse = withContext(Dispatchers.IO) {
        val config = configProvider()
        val request = request(config, listOf("actions", actionId), config.actionToken)
            .header(NONCE_HEADER, nonce)
            .post(jsonBody(ActionRequest.serializer(), ActionRequest(source)))
            .build()
        // A refused action (cooldown, failure) may come with a non-2xx status and a regular body.
        execute(writeClient, request, ActionResponse.serializer(), decodeErrorBody = true)
    }

    private suspend fun <T> get(
        serializer: KSerializer<T>,
        segments: List<String>,
        query: Map<String, String> = emptyMap(),
    ): T = withContext(Dispatchers.IO) {
        val config = configProvider()
        execute(readClient, request(config, segments, config.readToken, query).get().build(), serializer)
    }

    private fun request(
        config: ApiConfig,
        segments: List<String>,
        token: String,
        query: Map<String, String> = emptyMap(),
    ): Request.Builder {
        val builder = Request.Builder().url(endpoint(config.baseUrl, segments, query))
        if (token.isNotBlank()) {
            try {
                builder.header("Authorization", "Bearer $token")
            } catch (e: IllegalArgumentException) {
                // The original message would echo the token, so the cause is dropped on purpose.
                throw ApiException(ApiException.Reason.INVALID_TOKEN)
            }
        }
        return builder.header("Accept", "application/json")
    }

    private fun endpoint(baseUrl: String, segments: List<String>, query: Map<String, String>): HttpUrl {
        val base = baseUrl.trim().toHttpUrlOrNull()
            ?: throw ApiException(ApiException.Reason.INVALID_URL)
        val builder = base.newBuilder().addPathSegment("api").addPathSegment("v1")
        segments.forEach { builder.addPathSegment(it) }
        query.forEach { (name, value) -> builder.addQueryParameter(name, value) }
        return builder.build()
    }

    private fun <T> jsonBody(serializer: KSerializer<T>, value: T) =
        HomePulseJson.encodeToString(serializer, value).toRequestBody(JSON_MEDIA_TYPE)

    private fun <T> execute(
        client: OkHttpClient,
        request: Request,
        serializer: KSerializer<T>,
        decodeErrorBody: Boolean = false,
    ): T {
        try {
            return client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                if (response.code == 401) {
                    throw ApiException(ApiException.Reason.UNAUTHORIZED, response.code)
                }
                if (!response.isSuccessful && !decodeErrorBody) {
                    throw httpError(response.code, body)
                }
                try {
                    HomePulseJson.decodeFromString(serializer, body)
                } catch (e: SerializationException) {
                    throw if (response.isSuccessful) {
                        ApiException(ApiException.Reason.PARSE, cause = e)
                    } else {
                        httpError(response.code, body)
                    }
                }
            }
        } catch (e: ApiException) {
            throw e
        } catch (e: IOException) {
            throw ApiException(ApiException.Reason.NETWORK, cause = e)
        }
    }

    /** 403 is not a bad token: it also reports e.g. a protected container. */
    private fun httpError(code: Int, body: String): ApiException {
        val message = try {
            HomePulseJson.decodeFromString(ErrorBody.serializer(), body).error
        } catch (e: SerializationException) {
            null
        }
        return ApiException(ApiException.Reason.HTTP, code, serverMessage = message)
    }

    companion object {
        const val NONCE_HEADER = "X-Action-Nonce"
        private const val ACTION_TIMEOUT_SECS = 60L
        private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()

        fun defaultHttpClient(): OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .callTimeout(20, TimeUnit.SECONDS)
            .build()
    }
}
