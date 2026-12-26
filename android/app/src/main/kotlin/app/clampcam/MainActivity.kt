package app.clampcam

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.clampcam.link.PairingCode
import app.clampcam.ui.App
import app.clampcam.ui.AppActions
import app.clampcam.ui.Scan
import app.clampcam.ui.Setup

// UsbManager에 있지만 공개 상수가 아님.
private const val USB_STATE = "android.hardware.usb.action.USB_STATE"

class MainActivity : ComponentActivity() {
    private var setup by mutableStateOf(Setup())
    private var permissionBlocked = false
    private var scan by mutableStateOf<Scan?>(null)
    private var scanner: Scanner? = null

    private val askCamera = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        // 더 이상 물어볼 수 없으면 설정으로 안내.
        permissionBlocked = !granted && !shouldShowRequestPermissionRationale(Manifest.permission.CAMERA)
        refresh()
    }

    private val usbReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            setup = setup.copy(cable = intent.getBooleanExtra("connected", false))
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val actions = AppActions(
            allowCamera = { askCamera.launch(Manifest.permission.CAMERA) },
            openAppSettings = {
                open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
            },
            openDeveloperOptions = { open(Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS)) },
            openAboutPhone = { open(Intent(Settings.ACTION_DEVICE_INFO_SETTINGS)) },
            stop = { CameraService.running?.stopStreaming() },
            switchLens = { CameraService.running?.switchLens(it) },
            setZoom = { CameraService.running?.setZoom(it) },
            preview = { surface, size -> CameraService.running?.preview?.invoke(surface, size) },
            dim = ::dim,
            openWifiSettings = { open(Intent(Settings.ACTION_WIFI_SETTINGS)) },
            scan = ::startScan,
            cancelScan = ::endScan,
            scanPreview = { scanner?.setPreview(it) },
            cancelPairing = { CameraService.running?.scanned(null) },
            forget = { CameraService.running?.forget(it) },
        )
        setContent {
            val state = CameraService.state
            LaunchedEffect(state.live) { keepScreenOn(state.live) }
            // PC가 연결되면 카메라를 넘겨줌.
            LaunchedEffect(state.pc) { if (state.pc != null) endScan() }
            // 송출과 스캔 화면은 항상 어두우므로 시계와 아이콘을 밝게 함.
            val dark = state.live || scan != null
            LaunchedEffect(dark) {
                val style = SystemBarStyle.dark(Color.TRANSPARENT)
                if (dark) enableEdgeToEdge(style, style) else enableEdgeToEdge()
            }
            App(setup, state, CameraService.wifi, scan, actions)
        }
    }

    override fun onStart() {
        super.onStart()
        ContextCompat.registerReceiver(
            this, usbReceiver, IntentFilter(USB_STATE), ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    override fun onResume() {
        super.onResume()
        refresh()
    }

    override fun onStop() {
        unregisterReceiver(usbReceiver)
        endScan()
        CameraService.onHidden()
        super.onStop()
    }

    private fun startScan() {
        val next = Scanner(
            this,
            onRead = { text -> runOnUiThread { onRead(text) } },
            onError = { runOnUiThread { scan = scan?.copy(problem = Scan.Problem.CAMERA) } },
        )
        scanner = next
        scan = Scan(next.size)
    }

    private fun onRead(text: String) {
        // 이미 읽은 코드의 알림이 여러 번 올 수 있음.
        if (scan == null) return
        val code = PairingCode.parse(text)
        if (code == null) {
            scan = scan?.copy(problem = Scan.Problem.OTHER_CODE)
        } else {
            endScan()
            CameraService.running?.scanned(code)
        }
    }

    private fun endScan() {
        scan = null
        scanner?.close()
        scanner = null
    }

    private fun refresh() {
        val allowed = checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
        setup = setup.copy(
            camera = allowed,
            cameraBlocked = permissionBlocked,
            developer = isOn(Settings.Global.DEVELOPMENT_SETTINGS_ENABLED),
            debugging = isOn(Settings.Global.ADB_ENABLED),
        )
        if (allowed) CameraService.onVisible(this)
    }

    private fun isOn(name: String) = Settings.Global.getInt(contentResolver, name, 0) == 1

    private fun open(intent: Intent) {
        try {
            startActivity(intent)
        } catch (_: ActivityNotFoundException) {
            startActivity(Intent(Settings.ACTION_SETTINGS))
        }
    }

    private fun keepScreenOn(on: Boolean) {
        if (on) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }

    private fun dim(on: Boolean) {
        window.attributes = window.attributes.apply {
            screenBrightness = if (on) 0.01f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
        }
        WindowCompat.getInsetsController(window, window.decorView).run {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (on) hide(WindowInsetsCompat.Type.systemBars()) else show(WindowInsetsCompat.Type.systemBars())
        }
    }
}
