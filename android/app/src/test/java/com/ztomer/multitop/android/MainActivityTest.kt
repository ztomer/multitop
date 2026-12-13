package com.ztomer.multitop.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import com.ztomer.multitop.android.ui.Copy
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * The real activity, started under Robolectric: its wiring (the sealed store in
 * `noBackupFilesDir`, the camera probe, the screen) runs end to end on a phone
 * that has never paired, which opens on the pairing screen. The screens
 * themselves are tested per state in the ui package; this holds the one path
 * no screen test reaches, the activity's own onCreate.
 */
@RunWith(RobolectricTestRunner::class)
class MainActivityTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun anUnpairedPhoneOpensOnThePairingScreen() {
        compose.onNodeWithText(Copy.NOT_PAIRED).assertIsDisplayed()
        compose.onNodeWithText(Copy.PAIR).assertIsDisplayed()
    }
}
