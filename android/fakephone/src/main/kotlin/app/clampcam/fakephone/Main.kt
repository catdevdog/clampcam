package app.clampcam.fakephone

import app.clampcam.link.Camera
import app.clampcam.link.Command
import app.clampcam.link.Event
import app.clampcam.link.Identity
import app.clampcam.link.Lens
import app.clampcam.link.LinkInfo
import app.clampcam.link.PairingCode
import app.clampcam.link.PcBook
import app.clampcam.link.PhoneHello
import app.clampcam.link.PhoneHub
import app.clampcam.link.PhoneSession
import app.clampcam.link.QrReader
import app.clampcam.link.Route
import app.clampcam.link.SERVICE_TYPE
import app.clampcam.link.VideoSink
import app.clampcam.link.WifiHost
import java.io.File
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import javax.jmdns.JmDNS
import javax.jmdns.ServiceInfo
import kotlin.concurrent.thread

/**
 * 실제 폰 없이 PC 쪽을 시험하는 모의 폰. 연결 코드는 Android 앱과 같음.
 *
 * 사용법: `fakephone <후면.h264> <포트> [전면.h264]`. 후면은 1080p, 전면은 720p, AUD가 포함된 Annex B여야 함.
 * 포트는 케이블 연결용. 실행 중에 입력할 수 있는 명령:
 * - `stop`, `lens`: 폰에서 중지하거나 렌즈를 바꿈
 * - `scan <그림.pgm>`: QR 코드를 카메라로 비춤. 이때부터 네트워크 접속을 받음
 * - `forget`: 등록한 PC를 모두 지움
 * - `battery <잔량>`: 배터리가 바뀌고 충전을 시작함. 처음에는 76%이고 충전하지 않음
 */
fun main(args: Array<String>) {
    val back = Lens("back", "back", 0.5f, 10f, listOf(listOf(1920, 1080)), 30, true, -2f, 2f, focusLock = true, wbLock = true)
    val front = Lens("front", "front", 1f, 4f, listOf(listOf(1280, 720)), 30, false, -2f, 2f, wbLock = true)
    val files = listOfNotNull(back to args[0], args.getOrNull(2)?.let { front to it })
    val camera = FileCamera(files.associate { (lens, file) -> lens.id to Clip(lens.sizes[0], File(file).readBytes()) })
    val identity = Identity.create()
    val hello = PhoneHello(name = "모의 폰", app = "0.1.0", lenses = files.map { it.first }, id = identity.id)
    val listener = object : PhoneHub.Listener {
        override fun onLink(link: LinkInfo?) {
            println(if (link == null) summary(camera) else "연결됨: ${link.pc}, ${link.route}")
        }

        override fun onState(state: Event.State) = println(state)
    }
    val hub = PhoneHub(camera, listener)
    hub.setBattery(Event.Battery(76, charging = false))
    val wifi = Wifi(identity, hub, hello)
    ServerSocket(args[1].toInt(), 8, InetAddress.getLoopbackAddress()).use { server ->
        println("대기 중: ${server.localPort}")
        thread(isDaemon = true) {
            for (line in generateSequence(::readLine)) {
                val (command, value) = line.split(" ", limit = 2) + ""
                when (command) {
                    "stop" -> hub.stopFromPhone()
                    "lens" -> hub.switchLens(if (camera.lens == back.id) front else back)
                    "forget" -> wifi.forget()
                    "scan" -> wifi.scan(File(value))
                    "battery" -> hub.setBattery(Event.Battery(value.toInt(), charging = true))
                }
            }
        }
        while (true) {
            val socket = server.accept()
            thread(isDaemon = true) {
                socket.use {
                    it.tcpNoDelay = true
                    it.soTimeout = 5000
                    PhoneSession(
                        it.getInputStream(), it.getOutputStream(), hello, Route.USB, hub, ::nowUs,
                        disconnect = it::close,
                    ).run()
                }
            }
        }
    }
}

private fun summary(camera: FileCamera) =
    "연결 끝남. 키프레임 요청 ${camera.keyframeRequests}회, 최저 ${camera.lowestBitrate}bps"

/** 네트워크 연결. 실제 앱에서는 Android가 하는 알리기만 다름. */
private class Wifi(identity: Identity, hub: PhoneHub, hello: PhoneHello) {
    private val book = PcBook(null, save = {}, onChange = ::announce)
    private val host by lazy { WifiHost(identity, book, hub, { hello }, ::nowUs, port = 0) }
    private val network by lazy { JmDNS.create(LAN) }

    fun scan(file: File) {
        val (width, height, luma) = readPgm(file.readBytes())
        val text = QrReader().read(luma, width, width, height)
        val code = text?.let(PairingCode::parse)
        println("QR 코드: ${if (code == null) "읽지 못함 ($text)" else "읽음"}")
        code?.let(book::scanned)
    }

    fun forget() = book.pcs.forEach { book.forget(it.id) }

    private fun announce() {
        network.unregisterAllServices()
        // 같은 이름을 다시 쓰면 PC가 예전 값을 기억하고 있을 수 있음.
        val name = "clampcam-${System.nanoTime().toString(36)}"
        network.registerService(ServiceInfo.create("$SERVICE_TYPE.local.", name, host.port, 0, 0, host.properties()))
        println("Wi-Fi 대기 중: ${LAN.hostAddress}:${host.port}, 등록한 PC ${book.pcs.size}대")
    }

    private companion object {
        /** 인터넷으로 나갈 때 쓰는 주소. 실제로 보내지는 않음. */
        val LAN: InetAddress = DatagramSocket().use {
            it.connect(InetAddress.getByName("192.0.2.1"), 9)
            it.localAddress
        }
    }
}

private fun readPgm(bytes: ByteArray): Triple<Int, Int, ByteArray> {
    val header = Regex("P5\\s+(\\d+)\\s+(\\d+)\\s+255\\s").find(bytes.decodeToString(0, minOf(64, bytes.size)))!!
    val (width, height) = header.destructured
    return Triple(width.toInt(), height.toInt(), bytes.copyOfRange(header.value.length, bytes.size))
}

private fun nowUs() = System.nanoTime() / 1000

/** 렌즈 하나의 영상. */
private class Clip(val size: List<Int>, bytes: ByteArray) {
    class Unit(val data: ByteArray, val key: Boolean)

    val config: ByteArray
    val units: List<Unit>

    init {
        val nals = splitNals(bytes)
        fun type(nal: ByteArray) = nal[4].toInt() and 0x1f
        config = nals.filter { type(it) in 7..8 }.take(2).reduce(ByteArray::plus)
        val groups = mutableListOf<MutableList<ByteArray>>()
        for (nal in nals) {
            if (type(nal) == 9) groups += mutableListOf<ByteArray>()
            // MediaCodec처럼 SPS와 PPS는 따로 보냄.
            else if (type(nal) !in 7..8) groups.last() += nal
        }
        units = groups.map { g -> Unit(g.reduce(ByteArray::plus), g.any { type(it) == 5 }) }
    }
}

private class FileCamera(private val clips: Map<String, Clip>) : Camera {
    @Volatile
    var lens = ""
        private set

    @Volatile
    private var running: Thread? = null

    @Volatile
    private var wantKeyframe = false

    var keyframeRequests = 0
        private set
    var lowestBitrate = Int.MAX_VALUE
        private set

    override fun start(request: Command.Start, sink: VideoSink) {
        stop()
        lowestBitrate = request.bitrate
        lens = request.lens
        val clip = clips.getValue(lens)
        val units = clip.units
        sink.state(Event.State(true, lens, clip.size[0], clip.size[1], request.fps))
        val player = thread(start = false, name = "file-camera") {
            sink.config(clip.config)
            val began = System.nanoTime()
            // 시험에서 PC에 나온 시각과 비교해 지연을 잼.
            println("재생 시작: $began, ${began}부터")
            var index = 0
            var shown = 0L
            while (running === Thread.currentThread()) {
                if (wantKeyframe) {
                    wantKeyframe = false
                    while (!units[index].key) index = (index + 1) % units.size
                    // 건너뛴 만큼 일찍 시작한 것과 같음.
                    println("재생 시작: ${began + (shown - index) * 1_000_000_000L / request.fps}, ${System.nanoTime()}부터")
                }
                val unit = units[index]
                sink.frame(nowUs(), unit.key, ByteBuffer.wrap(unit.data))
                index = (index + 1) % units.size
                shown++
                val wait = began + shown * 1_000_000_000L / request.fps - System.nanoTime()
                if (wait > 0) Thread.sleep(wait / 1_000_000, (wait % 1_000_000).toInt())
            }
        }
        // 스레드가 running을 확인하므로 먼저 저장하고 시작.
        running = player
        player.start()
    }

    override fun stop() {
        val t = running ?: return
        running = null
        if (t !== Thread.currentThread()) t.join()
    }

    override fun set(change: Command.Set) = println(change)

    override fun requestKeyframe() {
        keyframeRequests++
        wantKeyframe = true
    }

    override fun setBitrate(bps: Int) {
        lowestBitrate = minOf(lowestBitrate, bps)
    }
}

/** 시작 코드(4바이트로 통일)를 포함해 NAL 단위로 나눔. */
private fun splitNals(b: ByteArray): List<ByteArray> {
    val starts = mutableListOf<Int>()
    var i = 0
    while (i + 3 <= b.size) {
        if (b[i].toInt() == 0 && b[i + 1].toInt() == 0 && b[i + 2].toInt() == 1) {
            starts += i + 3
            i += 3
        } else {
            i++
        }
    }
    return starts.mapIndexed { n, s ->
        var end = if (n + 1 < starts.size) starts[n + 1] - 3 else b.size
        while (end > s && b[end - 1].toInt() == 0) end--
        byteArrayOf(0, 0, 0, 1) + b.copyOfRange(s, end)
    }
}
