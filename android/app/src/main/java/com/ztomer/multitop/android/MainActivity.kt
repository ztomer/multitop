package com.ztomer.multitop.android

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.ztomer.multitop.android.api.LocalNetwork
import com.ztomer.multitop.android.api.ServerApi
import com.ztomer.multitop.android.pairing.Pairing
import com.ztomer.multitop.android.scan.CameraScanner
import com.ztomer.multitop.android.store.AesGcmSealer
import com.ztomer.multitop.android.store.KeystoreKey
import com.ztomer.multitop.android.store.PairingStore
import com.ztomer.multitop.android.ui.CameraAccess
import com.ztomer.multitop.android.ui.HostsController
import com.ztomer.multitop.android.ui.HostsPanel
import com.ztomer.multitop.android.ui.HostsState
import com.ztomer.multitop.android.ui.LocalNetworkFlow
import com.ztomer.multitop.android.ui.LocalNetworkStep
import com.ztomer.multitop.android.ui.PairingActions
import com.ztomer.multitop.android.ui.PairingController
import com.ztomer.multitop.android.ui.PairingScreen
import com.ztomer.multitop.android.ui.ScanSlot
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Wires the pairing screen to the real things: the store sealed by the
 * Keystore key, in `noBackupFilesDir`, the camera behind its permission, and
 * the paired server's read-only API on one background thread. The screens
 * themselves (PairingScreen, HostsPanel) are tested per state without any.
 */
class MainActivity : ComponentActivity() {
    private val network: ExecutorService = Executors.newSingleThreadExecutor()

    override fun onDestroy() {
        network.shutdownNow()
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val store = PairingStore(File(noBackupFilesDir, STORE_FILE), AesGcmSealer(KeystoreKey::get))
        val controller = PairingController(store)
        val hasCamera = packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)
        setContent {
            MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
                var access by remember { mutableStateOf(cameraAccess(hasCamera)) }
                val ask =
                    rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                        access = if (granted) CameraAccess.Granted else CameraAccess.Denied
                    }
                val actions =
                    PairingActions(
                        begin = {
                            controller.begin()
                            if (access == CameraAccess.Denied) {
                                access = CameraAccess.Asking
                                ask.launch(Manifest.permission.CAMERA)
                            }
                        },
                        submit = controller::submit,
                        cancel = controller::cancel,
                        unpair = controller::unpair,
                    )
                PairingScreen(controller.state, actions, paired = { Hosts(it) }) {
                    ScanSlot(access) { CameraScanner(controller::submit, Modifier.fillMaxSize()) }
                }
            }
        }
    }

    /** The paired server's hosts, read when the pairing is shown and on demand. */
    @Composable
    private fun Hosts(pairing: Pairing) {
        val lan = { LocalNetwork.allowed(this@MainActivity) }
        val hosts = remember(pairing) { HostsController(ServerApi(pairing, lan)::overview, network::execute) }
        // Android 17 drops LAN connections until ACCESS_LOCAL_NETWORK is granted (MON.LOCALNET);
        // the flow decides (and is tested), this performs its steps.
        val flow = rememberSaveable(saver = Saver({ it.saved() }, LocalNetworkFlow::restored)) { LocalNetworkFlow() }
        lateinit var perform: (LocalNetworkStep?) -> Unit
        val localNetwork =
            rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                perform(flow.answered(granted, shouldShowRequestPermissionRationale(LocalNetwork.PERMISSION)))
            }
        perform = { step ->
            when (step) {
                LocalNetworkStep.ASK -> {
                    flow.launching(shouldShowRequestPermissionRationale(LocalNetwork.PERMISSION))
                    localNetwork.launch(LocalNetwork.PERMISSION)
                }

                LocalNetworkStep.OPEN_SETTINGS -> {
                    openAppSettings()
                }

                LocalNetworkStep.READ -> {
                    hosts.refresh()
                }

                null -> {}
            }
        }
        val blocked = { hosts.state is HostsState.NoLocalNetwork }
        LaunchedEffect(hosts) {
            hosts.refresh()
            perform(flow.atStart(lan()))
        }
        LifecycleResumeEffect(hosts) {
            perform(flow.resumed(lan(), blocked()))
            onPauseOrDispose { }
        }
        HostsPanel(hosts.state, allowInSettings = flow.settingsOnly) { perform(flow.tapped(lan(), blocked())) }
    }

    /** The app's own settings page, where a finally denied permission is still allowed. */
    private fun openAppSettings() {
        startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
    }

    private fun cameraAccess(hasCamera: Boolean): CameraAccess =
        when {
            !hasCamera -> CameraAccess.Absent
            checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED -> CameraAccess.Granted
            else -> CameraAccess.Denied
        }

    private companion object {
        /** The sealed pairing, in `noBackupFilesDir`; the name every installed build has used. */
        const val STORE_FILE = "pairing.sealed"
    }
}
