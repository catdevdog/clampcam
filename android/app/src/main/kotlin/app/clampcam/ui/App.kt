package app.clampcam.ui

import android.util.Size
import android.view.Surface
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.clampcam.LinkState
import app.clampcam.WifiState
import app.clampcam.link.Lens
import app.clampcam.link.PairedPc

/** 연결하기 전에 폰에서 확인할 수 있는 준비 상태. */
data class Setup(
    val camera: Boolean = false,
    val cameraBlocked: Boolean = false,
    val developer: Boolean = false,
    val debugging: Boolean = false,
    val cable: Boolean = false,
)

/** QR 코드를 스캔하는 화면. */
data class Scan(val size: Size, val problem: Problem? = null) {
    enum class Problem { OTHER_CODE, CAMERA }
}

class AppActions(
    val allowCamera: () -> Unit = {},
    val openAppSettings: () -> Unit = {},
    val openDeveloperOptions: () -> Unit = {},
    val openAboutPhone: () -> Unit = {},
    val stop: () -> Unit = {},
    val switchLens: (Lens) -> Unit = {},
    val setZoom: (Float) -> Unit = {},
    val preview: (Surface?, Size) -> Unit = { _, _ -> },
    val dim: (Boolean) -> Unit = {},
    val openWifiSettings: () -> Unit = {},
    val scan: () -> Unit = {},
    val cancelScan: () -> Unit = {},
    val scanPreview: (Surface?) -> Unit = {},
    val cancelPairing: () -> Unit = {},
    val forget: (PairedPc) -> Unit = {},
)

@Composable
fun App(setup: Setup, link: LinkState, wifi: WifiState, scan: Scan?, actions: AppActions) {
    val scanning = scan != null && link.pc == null
    val colors = if (link.live || scanning) Dark else palette()
    BoxWithConstraints(Modifier.fillMaxSize().background(colors.back)) {
        val wide = maxWidth > maxHeight
        when {
            link.live -> LiveScreen(link, wide, actions)
            link.pc != null -> ConnectedScreen(link.pc, link.camera?.reason, colors)
            scan != null -> ScanScreen(scan, wide, actions)
            else -> SetupScreen(setup, wifi, wide, colors, actions)
        }
    }
}
