package com.ztomer.multitop.android.api

import android.content.pm.PackageManager
import com.ztomer.multitop.android.pairing.Fixtures
import com.ztomer.multitop.android.pairing.Pairing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

/**
 * MON.LOCALNET: Android 17 drops an app's LAN connections until it holds
 * ACCESS_LOCAL_NETWORK, and the paired server is a LAN address. The app must
 * declare it (else it can never be granted), ask for it from SDK 37, and never
 * open a socket without it: a call made without it says so, never a timeout.
 */
@RunWith(RobolectricTestRunner::class)
class LocalNetworkTest {
    @Test
    fun theMergedManifestDeclaresThePermission() {
        val context = RuntimeEnvironment.getApplication()
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        val requested = info.requestedPermissions.orEmpty().toList()
        assertEquals("android.permission.ACCESS_LOCAL_NETWORK", LocalNetwork.PERMISSION)
        assertTrue("$requested", LocalNetwork.PERMISSION in requested)
    }

    @Test
    fun itIsAskedForFromAndroid17UntilGranted() {
        assertTrue(LocalNetwork.mustAsk(sdk = 37, granted = false))
        assertTrue(LocalNetwork.mustAsk(sdk = 38, granted = false))
        assertFalse(LocalNetwork.mustAsk(sdk = 37, granted = true))
        assertFalse(LocalNetwork.mustAsk(sdk = 36, granted = false))
    }

    @Test
    fun withoutItNoCallIsMadeAndEachSaysWhy() {
        // TEST-NET-1: a socket opened here would hang until the timeout and come back Failed.
        val pairing = Pairing("192.0.2.1", 8091, "0".repeat(64), Fixtures.certificate("server"))
        val api = ServerApi(pairing, allowed = { false })
        assertEquals(Fetch.NoLocalNetwork, api.overview())
        assertEquals(Sent.NoLocalNetwork, api.pushStatus())
        assertEquals(Sent.NoLocalNetwork, api.post("/api/push/test", "{}"))
    }
}
