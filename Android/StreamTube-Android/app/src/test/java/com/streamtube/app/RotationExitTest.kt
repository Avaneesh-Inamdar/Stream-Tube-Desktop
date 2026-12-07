package com.streamtube.app

import com.streamtube.app.ui.RotationExit
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Leaving fullscreen by turning the device upright (#488). */
class RotationExitTest {
    @Test fun phoneTurnedUprightAfterLandscapeExits() {
        val r = RotationExit(naturalLandscape = false)
        assertFalse(r.onAngle(270))
        assertFalse(r.onAngle(5))
        assertTrue(r.onAngle(355))
    }

    @Test fun enteringFullscreenWhileUprightDoesNotExit() {
        val r = RotationExit(naturalLandscape = false)
        repeat(5) { assertFalse(r.onAngle(0)) }
    }

    @Test fun oneNoisySampleOrADiagonalResets() {
        val r = RotationExit(naturalLandscape = false)
        r.onAngle(90)
        assertFalse(r.onAngle(10))
        assertFalse(r.onAngle(45))
        assertFalse(r.onAngle(10))
        assertTrue(r.onAngle(15))
    }

    @Test fun tabletPortraitIsNinetyDegreesOff() {
        val r = RotationExit(naturalLandscape = true)
        assertFalse(r.onAngle(0))
        assertFalse(r.onAngle(5))
        assertFalse(r.onAngle(268))
        assertTrue(r.onAngle(272))
    }

    @Test fun unknownAngleIsIgnored() {
        val r = RotationExit(naturalLandscape = false)
        r.onAngle(90)
        assertFalse(r.onAngle(-1))
        assertFalse(r.onAngle(0))
        assertTrue(r.onAngle(0))
    }
}
