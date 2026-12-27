package app.clampcam.link

import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** 같은 PC가 다른 경로로 다시 접속했을 때 카메라가 꺼지지 않는지 확인. */
class PhoneHubTest {
    private val calls = LinkedBlockingQueue<Any>()
    private val links = LinkedBlockingQueue<String>()
    private lateinit var sink: VideoSink

    private val camera = object : Camera {
        override fun start(request: Command.Start, sink: VideoSink) {
            this@PhoneHubTest.sink = sink
            calls += request
            sink.state(Event.State(true, request.lens, request.width, request.height, request.fps))
            sink.config(byteArrayOf(1))
        }

        override fun stop() {
            calls += "stop"
        }

        override fun set(change: Command.Set) = Unit
        override fun requestKeyframe() {
            calls += "keyframe"
        }

        override fun setBitrate(bps: Int) = Unit
    }

    private val hub = PhoneHub(
        camera,
        object : PhoneHub.Listener {
            override fun onLink(link: LinkInfo?) {
                links += link?.route?.name ?: "none"
            }

            override fun onState(state: Event.State) = Unit
        },
        graceMs = 400,
    )
    private val open = mutableListOf<Socket>()

    private inner class Pc(id: String, route: Route) {
        val socket: Socket

        init {
            val phone: Socket
            ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use {
                socket = Socket(it.inetAddress, it.localPort)
                phone = it.accept()
            }
            open += socket
            socket.soTimeout = 3000
            val hello = PhoneHello(name = "폰", app = "1", lenses = emptyList())
            thread {
                PhoneSession(
                    phone.getInputStream(), phone.getOutputStream(), hello, route, hub, { 7 }, pcId = id,
                    disconnect = phone::close,
                ).run()
                phone.close()
            }
            send(Kind.HELLO, """{"protocol":1,"role":"pc","name":"PC","app":"1"}""")
        }

        fun send(kind: Int, json: String) = socket.getOutputStream().writeFrame(Frame(kind, json.encodeToByteArray()))
        fun read(): Frame = socket.getInputStream().readFrame()!!
        fun start(lens: String = "back") =
            send(Kind.CONTROL, """{"t":"start","lens":"$lens","width":1280,"height":720,"fps":30,"bitrate":8000000}""")

        fun kinds(count: Int) = List(count) { read().kind }
    }

    @AfterTest
    fun close() = open.forEach(Socket::close)

    private fun call(ms: Long = 3000) = calls.poll(ms, TimeUnit.MILLISECONDS)
    private fun frame(at: Long, key: Boolean) = sink.frame(at, key, ByteBuffer.wrap(byteArrayOf(9)))
    private val back = Command.Start("back", 1280, 720, 30, 8_000_000)

    @Test
    fun anotherRouteTakesOverWithoutRestartingTheCamera() {
        val wifi = Pc("a", Route.WIFI)
        assertEquals(Kind.HELLO, wifi.read().kind)
        wifi.start()
        assertEquals(back, call())
        assertEquals(listOf(Kind.CONTROL, Kind.VIDEO_CONFIG), wifi.kinds(2))
        frame(1, key = true)
        assertEquals(Kind.VIDEO, wifi.read().kind)

        val usb = Pc("a", Route.USB)
        assertEquals(Kind.HELLO, usb.read().kind)
        usb.start()
        assertEquals("keyframe", call())
        assertEquals(listOf(Kind.CONTROL, Kind.VIDEO_CONFIG), usb.kinds(2))
        // 새 연결에는 키프레임부터 보냄.
        frame(2, key = false)
        frame(3, key = true)
        assertEquals(3, usb.read().u64())

        // 이전 연결이 끊겨도 카메라는 그대로.
        wifi.socket.close()
        assertNull(call(700))
        frame(4, key = false)
        assertEquals(4, usb.read().u64())
    }

    @Test
    fun anotherRouteLearnsTheCurrentSettings() {
        val wifi = Pc("a", Route.WIFI)
        wifi.start()
        assertEquals(listOf(Kind.HELLO, Kind.CONTROL, Kind.VIDEO_CONFIG), wifi.kinds(3))
        wifi.send(Kind.CONTROL, """{"t":"set","ev":-0.5,"focus_lock":true}""")
        wifi.send(Kind.CONTROL, """{"t":"set","torch":true}""")
        // 폰이 앞의 명령을 처리한 뒤에 다른 길로 넘어감.
        wifi.send(Kind.CONTROL, """{"t":"keyframe"}""")
        assertEquals(back, call())
        assertEquals("keyframe", call())

        val usb = Pc("a", Route.USB)
        usb.start()
        assertEquals(Kind.HELLO, usb.read().kind)
        val state = LinkJson.decodeFromString(Event.serializer(), usb.read().payload.decodeToString()) as Event.State
        assertEquals(listOf(-0.5f, true, false, true), listOf(state.ev, state.focusLock, state.wbLock, state.torch))
    }

    @Test
    fun cameraStaysOnWhileTheSamePcComesBack() {
        val usb = Pc("a", Route.USB)
        usb.start()
        assertEquals(back, call())
        usb.socket.close()
        assertNull(call(150))

        val wifi = Pc("a", Route.WIFI)
        wifi.start()
        assertEquals("keyframe", call())
        assertEquals(listOf(Kind.HELLO, Kind.CONTROL, Kind.VIDEO_CONFIG), wifi.kinds(3))
        assertNull(call(700))
    }

    @Test
    fun cameraTurnsOffWhenNobodyComesBack() {
        val pc = Pc("a", Route.USB)
        pc.start()
        assertEquals(back, call())
        links.clear()
        pc.socket.close()
        assertEquals("stop", call())
        assertEquals("none", links.poll(1, TimeUnit.SECONDS))
        // 이제 다른 PC도 연결할 수 있음.
        assertEquals(Kind.HELLO, Pc("b", Route.WIFI).read().kind)
    }

    @Test
    fun anotherLensRestartsTheCamera() {
        val pc = Pc("a", Route.USB)
        pc.start()
        assertEquals(back, call())
        val other = Pc("a", Route.WIFI)
        other.start("front")
        assertEquals(back.copy(lens = "front"), call())
    }

    @Test
    fun anotherPcIsToldThatThePhoneIsBusy() {
        Pc("a", Route.USB).read()
        val other = Pc("b", Route.WIFI)
        val answer = other.read()
        assertEquals(Kind.ERROR, answer.kind)
        assertEquals("busy", LinkJson.decodeFromString(ErrorMessage.serializer(), answer.payload.decodeToString()).code)
    }

    @Test
    fun stoppingOnThePhoneWhileWaitingEndsTheWait() {
        val pc = Pc("a", Route.USB)
        pc.start()
        assertEquals(back, call())
        pc.socket.close()
        assertNull(call(100))
        hub.stopFromPhone()
        assertEquals("stop", call())
        assertEquals("none", generateSequence { links.poll(1, TimeUnit.SECONDS) }.last())
        assertNull(call(600))
    }

    @Test
    fun everyConnectionLearnsTheBatteryOnceAndWhenItChanges() {
        fun Pc.battery(): Event = LinkJson.decodeFromString(Event.serializer(), read().payload.decodeToString())
        val first = Event.Battery(80, charging = false)
        val second = Event.Battery(80, charging = true)
        hub.setBattery(first)
        val usb = Pc("a", Route.USB)
        assertEquals(Kind.HELLO, usb.read().kind)
        assertEquals(first, usb.battery())
        val wifi = Pc("a", Route.WIFI)
        assertEquals(Kind.HELLO, wifi.read().kind)
        assertEquals(first, wifi.battery())
        hub.setBattery(first)
        hub.setBattery(second)
        assertEquals(listOf<Event>(second, second), listOf(usb.battery(), wifi.battery()))
    }

    @Test
    fun removingAPcClosesItsConnection() {
        val pc = Pc("a", Route.WIFI)
        assertEquals(Kind.HELLO, pc.read().kind)
        hub.disconnect("b")
        hub.disconnect("a")
        val end = try {
            pc.socket.getInputStream().read()
        } catch (_: IOException) {
            -1
        }
        assertEquals(-1, end)
    }
}
