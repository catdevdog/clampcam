package app.clampcam

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.provider.Settings
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import app.clampcam.link.Event
import app.clampcam.link.Lens
import app.clampcam.link.LinkInfo
import app.clampcam.link.PairedPc
import app.clampcam.link.PairingCode
import app.clampcam.link.PhoneHello
import app.clampcam.link.PhoneHub
import app.clampcam.link.PhoneSession
import app.clampcam.link.Route
import java.io.IOException
import kotlin.concurrent.thread

private const val TAG = "Clampcam"
private const val SOCKET = "clampcam"
private const val NOTIFICATION = 1
private const val CHANNEL = "camera"
private const val ACTION_STOP = "app.clampcam.STOP"
private const val ACTION_QUIT = "app.clampcam.QUIT"

/** 화면에 보여 줄 연결 상태. */
data class LinkState(
    /** 연결된 PC 이름. */
    val pc: String? = null,
    val route: Route = Route.USB,
    val lenses: List<Lens> = emptyList(),
    val camera: Event.State? = null,
    /** 송출을 시작한 시각. [SystemClock.elapsedRealtime] 기준. */
    val liveSince: Long = 0,
) {
    val live get() = pc != null && camera?.streaming == true
}

/**
 * PC의 연결을 기다리고 영상을 보냄.
 *
 * 앱이 화면에 보이거나 PC가 연결된 동안에만 실행됨.
 */
class CameraService : Service() {
    private lateinit var engine: CameraEngine
    private lateinit var wakeLock: PowerManager.WakeLock
    private lateinit var wifiLock: WifiManager.WifiLock
    private lateinit var hub: PhoneHub
    private var wifiLink: WifiLink? = null

    @Volatile
    private var server: LocalServerSocket? = null

    private val identity by lazy { loadIdentity(this) }

    @Volatile
    private var closing = false

    private val batteryReceiver = object : BroadcastReceiver() {
        // 온도나 전압만 바뀌어도 불림. 같은 값은 hub가 거름.
        override fun onReceive(context: Context, intent: Intent) {
            readBattery(intent)?.let(hub::setBattery)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(
            CHANNEL,
            getString(R.string.notification_channel),
            NotificationManager.IMPORTANCE_LOW,
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        engine = CameraEngine(this)
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "clampcam:live")
        // 절전을 위해 Wi-Fi가 데이터를 모아서 보내면 영상이 끊겨 보임.
        wifiLock = getSystemService(WifiManager::class.java)
            .createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "clampcam:live")
        wifiLock.setReferenceCounted(false)
        hub = PhoneHub(engine, listener)
        try {
            enterForeground()
        } catch (e: IllegalStateException) {
            return giveUp(e)
        } catch (e: SecurityException) {
            return giveUp(e)
        }
        // 등록하면 지금 값을 바로 받음.
        ContextCompat.registerReceiver(
            this, batteryReceiver, IntentFilter(Intent.ACTION_BATTERY_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        running = this
        state = LinkState(lenses = engine.lenses.map { it.lens })
        thread(name = "clampcam-listen") {
            // 처음에는 키를 만드느라 조금 걸림.
            val link = WifiLink(this, identity, hub, ::hello, ::nowUs) { if (!closing) wifi = it }
            synchronized(this) { if (closing) link.close() else wifiLink = link }
            listen()
        }
    }

    private fun enterForeground() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            startForeground(NOTIFICATION, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA)
        } else {
            startForeground(NOTIFICATION, notification())
        }
    }

    /** 시작하는 사이에 사용자가 앱을 나가면 카메라 서비스가 허용되지 않음. 다시 열면 시작됨. */
    private fun giveUp(cause: Exception) {
        Log.w(TAG, "서비스를 시작할 수 없음", cause)
        stopSelf()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> stopStreaming()
            ACTION_QUIT -> stopSelf()
            else -> stopIfUnused()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        synchronized(this) {
            closing = true
            wifiLink?.close()
        }
        // 시작하지 못하고 끝나면 등록하기 전임.
        if (running === this) unregisterReceiver(batteryReceiver)
        running = null
        if (::hub.isInitialized) hub.close()
        // close만으로는 기다리는 accept가 끝나지 않음.
        server?.let {
            try {
                Os.shutdown(it.fileDescriptor, OsConstants.SHUT_RDWR)
            } catch (e: ErrnoException) {
                Log.w(TAG, "소켓 종료 실패", e)
            }
            it.close()
        }
        engine.release()
        if (wakeLock.isHeld) wakeLock.release()
        if (wifiLock.isHeld) wifiLock.release()
        state = LinkState()
        super.onDestroy()
    }

    fun stopStreaming() {
        hub.stopFromPhone()
    }

    fun switchLens(lens: Lens) {
        hub.switchLens(lens)
    }

    fun setZoom(zoom: Float) {
        hub.setZoomFromPhone(zoom)
    }

    /** null이면 등록을 그만둠. */
    fun scanned(code: PairingCode?) {
        wifiLink?.scanned(code)
    }

    fun forget(pc: PairedPc) {
        wifiLink?.forget(pc)
    }

    val preview get() = engine::setPreview

    private fun listen() {
        val listening = open() ?: return
        server = listening
        while (!closing) {
            val client = try {
                listening.accept()
            } catch (e: IOException) {
                if (!closing) Log.w(TAG, "연결 대기 중단", e)
                break
            }
            // 같은 PC가 이전 연결이 끊긴 것을 알기 전에 다시 접속할 수 있어, 따로 처리.
            thread(name = "clampcam-link") {
                client.use {
                    if (isAdb(it)) serve(it)
                }
            }
        }
    }

    /** 바로 전에 종료한 서비스가 이름을 아직 쓰고 있을 수 있어 잠시 재시도. */
    private fun open(): LocalServerSocket? {
        repeat(20) {
            if (closing) return null
            try {
                return LocalServerSocket(SOCKET)
            } catch (e: IOException) {
                if (it == 19) Log.e(TAG, "소켓을 열 수 없음", e)
                Thread.sleep(100)
            }
        }
        return null
    }

    /** 같은 폰의 다른 앱이 카메라 영상을 가져가지 못하게 함. */
    private fun isAdb(client: LocalSocket): Boolean {
        val uid = try {
            client.peerCredentials.uid
        } catch (_: IOException) {
            return false
        }
        return uid == Process.SHELL_UID || uid == Process.ROOT_UID
    }

    private fun serve(client: LocalSocket) {
        try {
            // PC는 1초마다 PING을 보냄.
            client.soTimeout = 5000
            PhoneSession(
                input = client.inputStream,
                output = client.outputStream,
                hello = hello(),
                route = Route.USB,
                hub = hub,
                clockUs = ::nowUs,
                disconnect = client::disconnect,
            ).run()
        } catch (e: IOException) {
            Log.w(TAG, "연결 실패", e)
        }
    }

    private fun hello() = PhoneHello(
        name = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL,
        app = BuildConfig.VERSION_NAME,
        lenses = state.lenses,
        id = identity.id,
    )

    private fun nowUs() = SystemClock.elapsedRealtimeNanos() / 1000

    private val listener = object : PhoneHub.Listener {
        override fun onLink(link: LinkInfo?) {
            if (closing) return
            state = when {
                link == null -> state.copy(pc = null, camera = null)
                // 경로만 바뀌면 송출은 이어짐.
                state.pc != null -> state.copy(pc = link.pc, route = link.route)
                else -> state.copy(pc = link.pc, route = link.route, camera = null)
            }
            refresh()
            if (link == null) mainExecutor.execute { stopIfUnused() }
        }

        override fun onState(state: Event.State) {
            if (!closing) show(state)
        }
    }

    private fun show(camera: Event.State) {
        val since = if (state.live && camera.streaming) state.liveSince else SystemClock.elapsedRealtime()
        state = state.copy(camera = camera, liveSince = since)
        refresh()
    }

    private fun refresh() {
        if (closing) return
        synchronized(wakeLock) {
            if (state.live && !wakeLock.isHeld) wakeLock.acquire(MAX_LIVE_MS)
            if (!state.live && wakeLock.isHeld) wakeLock.release()
            val wireless = state.live && state.route == Route.WIFI
            if (wireless && !wifiLock.isHeld) wifiLock.acquire()
            if (!wireless && wifiLock.isHeld) wifiLock.release()
        }
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION, notification())
    }

    private fun stopIfUnused() {
        if (state.pc == null && !visible) stopSelf()
    }

    private fun notification(): Notification {
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val live = state.live
        val text = if (live) getString(R.string.notification_live, state.pc) else getString(R.string.notification_waiting)
        val action = if (live) ACTION_STOP else ACTION_QUIT
        val label = getString(if (live) R.string.notification_stop else R.string.notification_quit)
        val pressed = PendingIntent.getService(
            this, 0, Intent(this, CameraService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_clamp)
            .setContentTitle(text)
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, label, pressed).build())
            .build()
    }

    companion object {
        private const val MAX_LIVE_MS = 24 * 60 * 60 * 1000L

        var state by mutableStateOf(LinkState())
            private set

        var wifi by mutableStateOf(WifiState())
            private set

        /** 실행 중인 서비스. 같은 프로세스의 화면에서만 사용. */
        var running: CameraService? by mutableStateOf(null)
            private set

        private var visible = false

        /** 화면이 보이고 카메라 권한이 있을 때 호출. */
        fun onVisible(context: Context) {
            visible = true
            context.startService(Intent(context, CameraService::class.java))
        }

        fun onHidden() {
            visible = false
            running?.stopIfUnused()
        }
    }
}

private fun readBattery(intent: Intent): Event.Battery? {
    val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
    val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
    if (level < 0 || scale <= 0) return null
    val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
    val charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
    return Event.Battery((level * 100 / scale).coerceAtMost(100), charging)
}

private fun LocalSocket.disconnect() {
    try {
        shutdownInput()
        shutdownOutput()
    } catch (_: IOException) {
        // 이미 끊김.
    }
}
