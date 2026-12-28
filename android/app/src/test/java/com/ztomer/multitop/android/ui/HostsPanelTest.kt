package com.ztomer.multitop.android.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import com.ztomer.multitop.android.api.HealthSummary
import com.ztomer.multitop.android.api.HostRow
import com.ztomer.multitop.android.api.Over
import com.ztomer.multitop.android.api.Overview
import com.ztomer.multitop.android.pairing.Fixtures
import com.ztomer.multitop.android.pairing.PairingPayload
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** One test per state of the hosts panel, and the words that carry each row's state. */
@RunWith(RobolectricTestRunner::class)
class HostsPanelTest {
    @get:Rule
    val compose = createComposeRule()

    private val read = HostRow("198.51.100.5", "gallery", 22, true, 87, false, true, emptyList())
    private val hot = HostRow("192.0.2.2", null, 22, true, 40, true, true, listOf(Over("disk", "/", 94.0)))
    private val unread = HostRow("192.0.2.3", "nas", 22, false, null, false, true, emptyList())
    private val gone = HostRow("192.0.2.4", "dnsbox", 22, false, null, false, false, emptyList())
    private val overview = Overview(HealthSummary(4, 1, 1, 2, 1), listOf(read, hot, unread, gone))
    private var refreshed = 0

    private fun show(state: HostsState) = compose.setContent { HostsPanel(state) { refreshed++ } }

    @Test
    fun aReadShowsTheServersCountAndEveryHost() {
        show(HostsState.Read(overview))
        compose.onNodeWithText("⚠ 1 healthy, 1 over a limit, 1 unreachable, 1 not read yet of 4 hosts").assertIsDisplayed()
        compose.onNodeWithText("✓ gallery: health 87/100").assertIsDisplayed()
        compose.onNodeWithText("⚠ 192.0.2.2: disk (/) 94%").assertIsDisplayed()
        compose.onNodeWithText("· nas: not read yet").assertIsDisplayed()
        compose.onNodeWithText("✗ dnsbox: unreachable").assertIsDisplayed()
        compose.onNodeWithText(HostsCopy.REFRESH).performClick()
        assertEquals(1, refreshed)
    }

    @Test
    fun readingSaysSoAndCannotBeStartedTwice() {
        show(HostsState.Reading(null))
        compose.onNodeWithText(HostsCopy.READING).assertIsDisplayed()
        compose.onNodeWithText(HostsCopy.REFRESH).assertIsNotEnabled()
    }

    @Test
    fun aFailureSaysWhyAndShowsTheLastReadAsTheLastRead() {
        show(HostsState.Failed("could not reach 203.0.113.20:8443: timeout", overview))
        compose.onNodeWithText("✗ Could not read the server: could not reach 203.0.113.20:8443: timeout").assertIsDisplayed()
        compose.onNodeWithText(HostsCopy.LAST_READ).assertIsDisplayed()
        compose.onNodeWithText("✓ gallery: health 87/100").assertIsDisplayed()
    }

    @Test
    fun noLocalNetworkNamesThePermissionAndOffersToAllowIt() {
        show(HostsState.NoLocalNetwork(overview))
        compose.onNodeWithText(HostsCopy.NO_LOCAL_NETWORK).assertIsDisplayed()
        assertTrue(HostsCopy.NO_LOCAL_NETWORK.startsWith("·"))
        assertTrue("android.permission.ACCESS_LOCAL_NETWORK" in HostsCopy.NO_LOCAL_NETWORK)
        compose.onNodeWithText(HostsCopy.LAST_READ).assertIsDisplayed()
        compose.onNodeWithText(HostsCopy.ALLOW_LOCAL_NETWORK).performClick()
        assertEquals(1, refreshed)
    }

    @Test
    fun afterAFinalDenialTheButtonSaysItOpensSettings() {
        compose.setContent { HostsPanel(HostsState.NoLocalNetwork(null), allowInSettings = true) { refreshed++ } }
        compose.onNodeWithText(HostsCopy.ALLOW_IN_SETTINGS).performClick()
        assertEquals(1, refreshed)
    }

    @Test
    fun thePairedScreenCarriesThePanel() {
        val printed = Fixtures.text("rust_server_pairing.txt").trim()
        val pairing = (PairingPayload.parse(printed) as PairingPayload.Parsed).pairing
        val actions = PairingActions({}, {}, {}, {})
        compose.setContent {
            PairingScreen(PairingState.Paired(pairing), actions, paired = { HostsPanel(HostsState.Read(overview)) {} }) {}
        }
        compose.onNodeWithText("✓ gallery: health 87/100").assertExists()
    }
}
