package com.ztomer.multitop.android.ui

import com.ztomer.multitop.android.ui.LocalNetworkStep.ASK
import com.ztomer.multitop.android.ui.LocalNetworkStep.OPEN_SETTINGS
import com.ztomer.multitop.android.ui.LocalNetworkStep.READ
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class LocalNetworkFlowTest {
    @Test
    fun `asked once at start, and never re-asked at a later start`() {
        val flow = LocalNetworkFlow()
        assertNull(flow.atStart(allowed = true))
        assertEquals(ASK, flow.atStart(allowed = false))
        flow.launching(rationale = false)
        assertEquals(READ, flow.answered(granted = true, rationale = false))
        assertNull(LocalNetworkFlow.restored(flow.saved()).atStart(allowed = false))
    }

    @Test
    fun `a first denial re-asks on tap, a second is final and the tap opens settings`() {
        val flow = LocalNetworkFlow()
        flow.launching(rationale = false)
        assertEquals(READ, flow.answered(granted = false, rationale = true))
        assertFalse(flow.settingsOnly)
        assertEquals(ASK, flow.tapped(allowed = false, blocked = true))
        flow.launching(rationale = true)
        assertEquals(READ, flow.answered(granted = false, rationale = false))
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
    fun `allowed while away reads on return`() {
        val flow = LocalNetworkFlow(asked = true, denied = true, settingsOnly = true)
        assertEquals(READ, flow.resumed(allowed = true, blocked = true))
        assertNull(flow.resumed(allowed = true, blocked = false))
        assertNull(flow.resumed(allowed = false, blocked = true))
        assertEquals(READ, flow.tapped(allowed = true, blocked = true))
        assertEquals(READ, flow.tapped(allowed = true, blocked = false))
    }
}
