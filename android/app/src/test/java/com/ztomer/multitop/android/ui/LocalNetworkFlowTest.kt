package com.ztomer.multitop.android.ui

import com.ztomer.multitop.android.ui.LocalNetworkStep.ASK
import com.ztomer.multitop.android.ui.LocalNetworkStep.ASK_NOTIFICATIONS
import com.ztomer.multitop.android.ui.LocalNetworkStep.OPEN_SETTINGS
import com.ztomer.multitop.android.ui.LocalNetworkStep.READ
import com.ztomer.multitop.android.ui.LocalNetworkStep.START_AND_READ
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class LocalNetworkFlowTest {
    @Test
    fun `asked once at start, then notifications, and never re-asked at a later start`() {
        val flow = LocalNetworkFlow()
        assertEquals(ASK_NOTIFICATIONS, flow.atStart(allowed = true))
        assertEquals(ASK, flow.atStart(allowed = false))
        flow.launching(rationale = false)
        assertEquals(listOf(START_AND_READ, ASK_NOTIFICATIONS), flow.answered(granted = true, rationale = false))
        assertNull(LocalNetworkFlow.restored(flow.saved()).atStart(allowed = false))
    }

    @Test
    fun `a first denial re-asks on tap, a second is final and the tap opens settings`() {
        val flow = LocalNetworkFlow()
        flow.launching(rationale = false)
        assertEquals(listOf(READ, ASK_NOTIFICATIONS), flow.answered(granted = false, rationale = true))
        assertFalse(flow.settingsOnly)
        assertEquals(ASK, flow.tapped(allowed = false, blocked = true))
        flow.launching(rationale = true)
        assertEquals(listOf(READ), flow.answered(granted = false, rationale = false))
        assertTrue(flow.settingsOnly)
        assertEquals(OPEN_SETTINGS, flow.tapped(allowed = false, blocked = true))
        assertTrue(LocalNetworkFlow.restored(flow.saved()).settingsOnly)
    }

    @Test
    fun `a dismissed first dialog is not final`() {
        val flow = LocalNetworkFlow()
        flow.launching(rationale = false)
        flow.answered(granted = false, rationale = false)
        assertFalse(flow.settingsOnly)
        assertEquals(ASK, flow.tapped(allowed = false, blocked = true))
    }

    @Test
    fun `allowed while away reads on return and registers again`() {
        val flow = LocalNetworkFlow(asked = true, denied = true, settingsOnly = true)
        assertEquals(START_AND_READ, flow.resumed(allowed = true, blocked = true))
        assertNull(flow.resumed(allowed = true, blocked = false))
        assertNull(flow.resumed(allowed = false, blocked = true))
        assertEquals(START_AND_READ, flow.tapped(allowed = true, blocked = true))
        assertEquals(READ, flow.tapped(allowed = true, blocked = false))
    }
}
