package com.aryantyagi.pixelmirror

import android.app.Activity
import android.os.Build
import android.view.RoundedCorner
import android.view.WindowInsets
import org.json.JSONObject

object DeviceTelemetry {
    fun extract(activity: Activity): JSONObject {
        val metrics = activity.windowManager.currentWindowMetrics
        val bounds = metrics.bounds
        val widthPx = bounds.width()
        val heightPx = bounds.height()
        val densityDpi = activity.resources.displayMetrics.densityDpi
        val density = activity.resources.displayMetrics.density

        // Extract corner radius (Android 12+ RoundedCorner API, fallback 28dp for Pixel 9a)
        var cornerRadiusDp = 28.0
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val topLeft = metrics.windowInsets.getRoundedCorner(RoundedCorner.POSITION_TOP_LEFT)
            if (topLeft != null && topLeft.radius > 0) {
                cornerRadiusDp = topLeft.radius / density.toDouble()
            }
        }

        // Extract DisplayCutout bounds & classify cutout type
        val cutout = metrics.windowInsets.displayCutout
        var cutoutType = "none"
        val cutoutBounds = JSONObject().apply {
            put("x", 0)
            put("y", 0)
            put("width", 0)
            put("height", 0)
        }

        if (cutout != null && cutout.boundingRects.isNotEmpty()) {
            val rect = cutout.boundingRects.first()
            val w = rect.width()
            val h = rect.height()
            cutoutType = when {
                w > h * 1.6 -> "pill"
                w > 0 && h > 0 -> "punch_hole"
                else -> "none"
            }
            cutoutBounds.apply {
                put("x", rect.left)
                put("y", rect.top)
                put("width", w)
                put("height", h)
            }
        }

        return JSONObject().apply {
            put("model_name", Build.MODEL)
            put("manufacturer", Build.MANUFACTURER)
            put("screen_width_px", widthPx)
            put("screen_height_px", heightPx)
            put("density_dpi", densityDpi)
            put("corner_radius_dp", cornerRadiusDp)
            put("camera_cutout_type", cutoutType)
            put("camera_cutout_bounds", cutoutBounds)
        }
    }
}
