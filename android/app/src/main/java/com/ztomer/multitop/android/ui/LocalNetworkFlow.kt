package com.ztomer.multitop.android.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** One thing the activity does next in the local network permission flow. */
enum class LocalNetworkStep {
    /** Launch the system's ACCESS_LOCAL_NETWORK request. */
    ASK,

    /** The system will show no dialog any more: open the app's settings page. */
    OPEN_SETTINGS,

    /** Read the hosts again. */
    READ,
}

/**
 * The decisions of MON.LOCALNET's permission flow, kept out of the activity so
 * they are tested: Android 17 drops LAN connections until ACCESS_LOCAL_NETWORK
 * is granted. Asked once at start; a denial is final when the system will not
 * explain again -- after a second denial, or at once when it was already final
 * -- and a dismissed first dialog is not. Its three facts are [saved] across
 * recreation, so a rotation neither re-asks nor forgets a final denial.
 */
class LocalNetworkFlow(
    private var asked: Boolean = false,
    private var denied: Boolean = false,
    settingsOnly: Boolean = false,
) {
    /** After a final denial the button opens the app's settings, and says so. */
    var settingsOnly: Boolean by mutableStateOf(settingsOnly)
        private set

    private var rationaleBefore = false

    fun atStart(allowed: Boolean): LocalNetworkStep? =
        when {
            allowed || asked -> null
            else -> LocalNetworkStep.ASK
        }

    /** The request is about to be launched; [rationale] is what the system says before it. */
    fun launching(rationale: Boolean) {
        rationaleBefore = rationale
    }

    /** The system's answer, and whether it would explain the permission again now. */
    fun answered(
        granted: Boolean,
        rationale: Boolean,
    ): LocalNetworkStep {
        if (!granted) {
            settingsOnly = !rationale && (rationaleBefore || denied)
            denied = true
        }
        asked = true
        return LocalNetworkStep.READ
    }

    /** The panel's button: [blocked] when the last read was refused for want of the permission. */
    fun tapped(
        allowed: Boolean,
        blocked: Boolean,
    ): LocalNetworkStep =
        when {
            allowed -> LocalNetworkStep.READ
            settingsOnly -> LocalNetworkStep.OPEN_SETTINGS
            else -> LocalNetworkStep.ASK
        }

    /** Back in the app: allowed in Settings while away reads at once, untapped. */
    fun resumed(
        allowed: Boolean,
        blocked: Boolean,
    ): LocalNetworkStep? = if (allowed && blocked) LocalNetworkStep.READ else null

    fun saved(): List<Boolean> = listOf(asked, denied, settingsOnly)

    companion object {
        fun restored(saved: List<Boolean>): LocalNetworkFlow = LocalNetworkFlow(saved[0], saved[1], saved[2])
    }
}
