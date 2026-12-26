package app.clampcam

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.util.AtomicFile
import android.util.Log
import androidx.core.content.ContextCompat
import app.clampcam.link.Identity
import app.clampcam.link.PairedPc
import app.clampcam.link.PairingCode
import app.clampcam.link.PcBook
import app.clampcam.link.PhoneHello
import app.clampcam.link.PhoneHub
import app.clampcam.link.SERVICE_TYPE
import app.clampcam.link.WIFI_PORT
import app.clampcam.link.WifiHost
import app.clampcam.link.tetherAddress
import java.io.File
import java.io.IOException
import java.net.Inet4Address
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.random.Random

private const val TAG = "Clampcam"
private const val PAIRING_LIMIT_MIN = 5L

/** 공개된 이름은 아니지만 Android 10부터 계속 쓰이는 알림. */
private const val TETHER_STATE = "android.net.conn.TETHER_STATE_CHANGED"

/** 화면에 보여 줄 Wi-Fi 상태. */
data class WifiState(
    val pcs: List<PairedPc> = emptyList(),
    /** QR 코드를 읽고 PC를 기다리는 중. */
    val waiting: Boolean = false,
    /** PC에 직접 입력할 수 있는 주소. Wi-Fi도 USB 테더링도 쓰지 않으면 null. */
    val address: String? = null,
)

/** 이 폰의 키. 백업과 기기 이전에 포함되지 않는 곳에 저장. */
fun loadIdentity(context: Context): Identity {
    val file = privateFile(context, "identity.json")
    if (file.baseFile.exists()) {
        try {
            return Identity.load(file.readFully().decodeToString())
        } catch (e: Exception) {
            // 읽을 수 없으면 새로 만듦. PC에서 다시 등록해야 함.
            Log.w(TAG, "키를 읽을 수 없음", e)
        }
    }
    return Identity.create().also { file.save(it.save()) }
}

private fun privateFile(context: Context, name: String) = AtomicFile(File(context.noBackupFilesDir, name))

private fun AtomicFile.save(text: String) {
    val out = startWrite()
    try {
        out.write(text.encodeToByteArray())
        finishWrite(out)
    } catch (e: IOException) {
        failWrite(out)
        Log.w(TAG, "저장 실패", e)
    }
}

/**
 * 같은 네트워크에 있는 PC의 접속을 받음.
 *
 * 등록한 PC가 있거나 등록하는 중일 때만 접속을 받고 네트워크에 알림.
 */
class WifiLink(
    private val context: Context,
    private val identity: Identity,
    private val hub: PhoneHub,
    private val hello: () -> PhoneHello,
    private val clockUs: () -> Long,
    private val onState: (WifiState) -> Unit,
) {
    private val nsd = context.getSystemService(NsdManager::class.java)
    private val networks = context.getSystemService(ConnectivityManager::class.java)

    // 끝난 뒤에 도착한 네트워크 알림은 버림. 기본값이면 예외가 나서 앱이 종료됨.
    private val worker = ScheduledThreadPoolExecutor(
        1, { Thread(it, "clampcam-net") }, ThreadPoolExecutor.DiscardPolicy(),
    ).apply { removeOnCancelPolicy = true }
    private val file = privateFile(context, "pcs.json")
    private val book = PcBook(
        saved = if (file.baseFile.exists()) runCatching { file.readFully().decodeToString() }.getOrNull() else null,
        save = file::save,
        onChange = ::update,
    )

    // 아래 값은 worker에서만 바꿈.
    private var host: WifiHost? = null
    private var advertised: NsdManager.RegistrationListener? = null
    private var expiry: ScheduledFuture<*>? = null
    private var address: String? = null
    private var tether: String? = null

    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
            setAddress(properties.linkAddresses.map { it.address }.firstOrNull { it is Inet4Address }?.hostAddress)
        }

        override fun onLost(network: Network) = setAddress(null)
    }

    private val tetherReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = onWorker {
            val found = tetherAddress()
            if (found != tether) {
                tether = found
                refresh()
            }
        }
    }

    init {
        val request = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
            .build()
        networks.registerNetworkCallback(request, callback)
        // 테더링은 시스템과 다른 UID에서 돌아 NOT_EXPORTED로는 받지 못함. 시스템만 보낼 수 있는 알림이고 내용은 쓰지 않음.
        ContextCompat.registerReceiver(
            context, tetherReceiver, IntentFilter(TETHER_STATE), ContextCompat.RECEIVER_EXPORTED,
        )
        update()
    }

    private fun setAddress(value: String?) = onWorker {
        if (value != address) {
            address = value
            refresh()
        }
    }

    fun scanned(code: PairingCode?) {
        onWorker {
            expiry?.cancel(false)
            // QR 코드를 읽어 놓고 잊어버린 경우 계속 접속을 받지 않게 함.
            expiry = code?.let { worker.schedule({ book.scanned(null) }, PAIRING_LIMIT_MIN, TimeUnit.MINUTES) }
        }
        book.scanned(code)
    }

    fun forget(pc: PairedPc) {
        book.forget(pc.id)
        hub.disconnect(pc.id)
    }

    fun close() {
        networks.unregisterNetworkCallback(callback)
        context.unregisterReceiver(tetherReceiver)
        onWorker {
            expiry?.cancel(false)
            hide()
            host?.close()
        }
        worker.shutdown()
    }

    private fun update() = onWorker(::refresh)

    private fun onWorker(task: () -> Unit) = worker.execute(task)

    private fun refresh() {
        hide()
        if (book.waiting == null && book.pcs.isEmpty()) {
            host?.close()
            host = null
        } else {
            try {
                val current = host ?: WifiHost(identity, book, hub, hello, clockUs).also { host = it }
                show(current)
            } catch (e: IOException) {
                Log.w(TAG, "네트워크 접속을 받을 수 없음", e)
            }
        }
        val port = host?.port ?: WIFI_PORT
        val shown = (address ?: tether)?.let { if (port == WIFI_PORT) it else "$it:$port" }
        onState(WifiState(book.pcs, book.waiting != null, shown))
    }

    private fun show(host: WifiHost) {
        val info = NsdServiceInfo().apply {
            // 같은 이름을 다시 쓰면 PC가 예전 값을 기억하고 있을 수 있음.
            serviceName = "clampcam-%08x".format(Random.nextInt())
            serviceType = SERVICE_TYPE
            port = host.port
            host.properties().forEach { (key, value) -> setAttribute(key, value) }
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) = Unit
            override fun onServiceUnregistered(info: NsdServiceInfo) = Unit
            override fun onUnregistrationFailed(info: NsdServiceInfo, code: Int) = Unit
            override fun onRegistrationFailed(info: NsdServiceInfo, code: Int) {
                Log.w(TAG, "네트워크에 알릴 수 없음: $code")
            }
        }
        nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        advertised = listener
    }

    private fun hide() {
        // 등록에 실패했으면 예외가 남.
        advertised?.let { runCatching { nsd.unregisterService(it) } }
        advertised = null
    }
}
