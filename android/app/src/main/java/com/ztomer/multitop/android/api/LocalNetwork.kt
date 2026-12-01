package com.ztomer.multitop.android.api

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build

/**
 * Android 17's local network protection (MON.LOCALNET): from API 37 the system
 * drops an app's connections to LAN addresses until it holds
 * ACCESS_LOCAL_NETWORK, and the paired server is a LAN address. The drop is
 * silent -- every call ran to its 10 s timeout -- so [ServerApi] reads
 * [allowed] before each call and answers NoLocalNetwork instead of a socket.
 */
object LocalNetwork {
    const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

    /** Android 17, the first release that enforces it. */
    const val FIRST_SDK = 37

    fun mustAsk(
        sdk: Int,
        granted: Boolean,
    ): Boolean = sdk >= FIRST_SDK && !granted

    /** Whether this app may reach the LAN now; read at each call, so a grant takes effect at once. */
    fun allowed(context: Context): Boolean =
        !mustAsk(Build.VERSION.SDK_INT, context.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED)
}
