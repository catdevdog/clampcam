package app.clampcam

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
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
import app.clampcam.ui.App
import app.clampcam.ui.AppActions
import app.clampcam.ui.Setup

// UsbManager에 있지만 공개 상수가 아님.
private const val USB_STATE = "android.hardware.usb.action.USB_STATE"

class MainActivity : ComponentActivity() {
    private var setup by mutableStateOf(Setup())
    private var permissionBlocked = false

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
        )
        setContent {
            val state = CameraService.state
            LaunchedEffect(state.live) { keepScreenOn(state.live) }
            App(setup, state, actions)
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
        CameraService.onHidden()
        super.onStop()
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
