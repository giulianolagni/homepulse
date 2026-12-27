package com.giuliano.homepulse.mobile

import android.content.Context
import com.giuliano.homepulse.mobile.data.ApiException

/** Portuguese, user facing description of a failed API call. */
fun Context.describeError(error: Throwable): String {
    val apiError = error as? ApiException ?: return getString(R.string.error_network)
    return when (apiError.reason) {
        ApiException.Reason.INVALID_URL -> getString(R.string.error_invalid_url)
        ApiException.Reason.INVALID_TOKEN -> getString(R.string.error_invalid_token)
        ApiException.Reason.UNAUTHORIZED -> getString(R.string.error_unauthorized)
        ApiException.Reason.HTTP -> {
            val summary = getString(R.string.error_http, apiError.statusCode ?: 0)
            apiError.serverMessage?.let { "$summary $it" } ?: summary
        }
        ApiException.Reason.NETWORK -> getString(R.string.error_network)
        ApiException.Reason.PARSE -> getString(R.string.error_parse)
    }
}
