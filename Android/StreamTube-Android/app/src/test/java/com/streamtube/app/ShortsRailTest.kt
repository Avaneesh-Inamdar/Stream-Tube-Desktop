package com.streamtube.app

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Surface
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import com.streamtube.app.data.prefs.AppSettings
import com.streamtube.app.ui.screens.shorts.ShortsActionRail
import com.streamtube.app.ui.theme.StreamTubeTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Shorts action rail must stay compact instead of covering much of the video (#628). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = "w360dp-h800dp-normal-long-notround-port-420dpi-keyshidden-nonav")
class ShortsRailTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun hostRail(showComments: Boolean) {
        compose.setContent {
            StreamTubeTheme(AppSettings()) {
                Surface(Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxSize()) {
                        ShortsActionRail(
                            likeLabel = "11K",
                            likeActive = false,
                            dislikeLabel = "Dislike",
                            dislikeActive = false,
                            showComments = showComments,
                            onLike = {},
                            onDislike = {},
                            onComments = {},
                            onShare = {},
                            onMore = {},
                            modifier = Modifier.align(Alignment.BottomEnd).padding(end = 8.dp, bottom = 28.dp).testTag("shorts_rail"),
                        )
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    private fun railHeightDp(): Float =
        compose.onNodeWithTag("shorts_rail").fetchSemanticsNode().boundsInRoot.height / compose.density.density

    private fun assertComfortableTouchTargets(expectedButtons: Int) {
        val density = compose.density.density
        val buttons = compose.onAllNodes(hasClickAction()).fetchSemanticsNodes()
        assertEquals(expectedButtons, buttons.size)
        buttons.forEachIndexed { i, node ->
            val width = node.boundsInRoot.width / density
            val height = node.boundsInRoot.height / density
            assertTrue("button $i is too narrow: $width dp", width >= 48f - 0.5f)
            assertTrue("button $i is too short: $height dp", height >= 48f - 0.5f)
        }
    }

    @Test
    fun compactRailWithComments() {
        hostRail(showComments = true)
        assertComfortableTouchTargets(5)
        // 4 labelled buttons (2 + 34 + 14 + 2 = 52dp) + unlabelled 48dp + 4 gaps of 4dp = 272dp.
        val height = railHeightDp()
        assertTrue("rail should stay compact, was $height dp", height <= 274f)
        assertTrue("rail collapsed unexpectedly: $height dp", height >= 268f)
    }

    @Test
    fun compactRailWithoutComments() {
        hostRail(showComments = false)
        assertComfortableTouchTargets(4)
        // 3 labelled buttons (52dp each) + unlabelled 48dp + 3 gaps of 4dp = 216dp.
        val height = railHeightDp()
        assertTrue("rail should stay compact, was $height dp", height <= 218f)
        assertTrue("rail collapsed unexpectedly: $height dp", height >= 212f)
    }
}
