package com.streamtube.app.ui

/**
 * Decides when turning the device upright should leave fullscreen (#488). While a
 * landscape video is fullscreen the activity is locked to landscape, so the
 * configuration never reports portrait; this reads the sensor angle instead.
 *
 * Angles are OrientationEventListener degrees. On a phone 0 is upright portrait;
 * on a tablet whose natural orientation is landscape, portrait is near 90 or 270.
 * The device must first be seen in landscape (so entering fullscreen while still
 * upright doesn't exit at once), then read upright twice in a row.
 */
class RotationExit(private val naturalLandscape: Boolean) {
    private var armed = false
    private var upright = 0

    /** Feeds one sensor reading; true when fullscreen should end. */
    fun onAngle(angle: Int): Boolean {
        if (angle < 0) return false
        val a = angle % 360
        val near = { center: Int -> val d = Math.abs(a - center); minOf(d, 360 - d) <= 25 }
        val portrait = if (naturalLandscape) near(90) || near(270) else near(0)
        val landscape = if (naturalLandscape) near(0) || near(180) else near(90) || near(270)
        when {
            landscape -> { armed = true; upright = 0 }
            portrait && armed -> { upright++; if (upright >= 2) { armed = false; upright = 0; return true } }
            else -> upright = 0
        }
        return false
    }
}
