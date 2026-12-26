package app.clampcam.fakephone

import app.clampcam.link.Camera
import app.clampcam.link.Command
import app.clampcam.link.Event
import app.clampcam.link.Lens
import app.clampcam.link.PhoneHello
import app.clampcam.link.PhoneSession
import app.clampcam.link.VideoSink
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import kotlin.concurrent.thread

/**
 * 실제 폰 없이 PC 쪽을 시험하는 모의 폰. 연결 코드는 Android 앱과 같음.
 *
 * 사용법: `fakephone <후면.h264> <포트> [전면.h264]`. 후면은 1080p, 전면은 720p, AUD가 포함된 Annex B여야 함.
 * 실행 중에 `stop`이나 `lens`를 입력하면 사용자가 폰에서 중지하거나 렌즈를 바꾼 것처럼 동작함.
 */
fun main(args: Array<String>) {
    val back = Lens("back", "back", 0.5f, 10f, listOf(listOf(1920, 1080)), 30, true)
    val front = Lens("front", "front", 1f, 4f, listOf(listOf(1280, 720)), 30, false)
    val files = listOfNotNull(back to args[0], args.getOrNull(2)?.let { front to it })
    val camera = FileCamera(files.associate { (lens, file) -> lens.id to Clip(lens.sizes[0], File(file).readBytes()) })
    val hello = PhoneHello(
        name = "모의 폰",
        app = "0.1.0",
        lenses = files.map { it.first },
    )
    val listener = object : PhoneSession.Listener {
        override fun onConnected(pcName: String) = println("연결됨: $pcName")
        override fun onState(state: Event.State) = println(state)
    }
    ServerSocket(args[1].toInt(), 1, InetAddress.getLoopbackAddress()).use { server ->
        println("대기 중: ${server.localPort}")
        thread(isDaemon = true) {
            for (line in generateSequence(::readLine)) {
                when (line) {
                    "stop" -> session?.stopFromPhone()
                    "lens" -> session?.switchLens(if (camera.lens == back.id) front else back)
                }
            }
        }
        while (true) {
            server.accept().use { socket ->
                socket.tcpNoDelay = true
                socket.soTimeout = 5000
                val current = PhoneSession(
                    socket.getInputStream(), socket.getOutputStream(), hello, camera, ::nowUs, listener, socket::close,
                )
                session = current
                current.run()
                println("연결 끝남. 키프레임 요청 ${camera.keyframeRequests}회, 최저 ${camera.lowestBitrate}bps")
            }
        }
    }
}

@Volatile
private var session: PhoneSession? = null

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
            println("재생 시작: $began")
            var index = 0
            var shown = 0L
            while (running === Thread.currentThread()) {
                if (wantKeyframe) {
                    wantKeyframe = false
                    while (!units[index].key) index = (index + 1) % units.size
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
