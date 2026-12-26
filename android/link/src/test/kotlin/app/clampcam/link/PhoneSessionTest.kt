package app.clampcam.link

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
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PhoneSessionTest {
    private val calls = LinkedBlockingQueue<Any>()
    private var sink: VideoSink? = null
    private var shown: LinkInfo? = null

    private val camera = object : Camera {
        override fun start(request: Command.Start, sink: VideoSink) {
            this@PhoneSessionTest.sink = sink
            calls += request
            sink.state(Event.State(true, request.lens, request.width, request.height, request.fps))
        }

        override fun stop() {
            calls += "stop"
        }

        override fun set(change: Command.Set) {
            calls += change
        }

        override fun requestKeyframe() {
            calls += "keyframe"
        }

        override fun setBitrate(bps: Int) {
            calls += bps
        }
    }

    private val back = Lens("back", "back", 1f, 8f, listOf(listOf(1280, 720)), 60, false)
    private val front = Lens("front", "front", 1f, 4f, listOf(listOf(1280, 720)), 30, false)
    private val states = LinkedBlockingQueue<Event.State>()
    private val pc: Socket
    private val phone: Socket
    private val hub: PhoneHub
    private val runner: Thread

    init {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use {
            pc = Socket(it.inetAddress, it.localPort)
            phone = it.accept()
        }
        pc.soTimeout = 3000
        hub = PhoneHub(
            camera,
            object : PhoneHub.Listener {
                override fun onLink(link: LinkInfo?) {
                    if (link != null && link != shown) calls += link
                    shown = link
                }

                override fun onState(state: Event.State) {
                    states += state
                }
            },
            graceMs = 100,
        )
        val hello = PhoneHello(name = "폰", app = "1", lenses = listOf(back, front))
        val session = PhoneSession(
            phone.getInputStream(), phone.getOutputStream(), hello, Route.USB, hub, { 7 }, disconnect = phone::close,
        )
        runner = thread { session.run() }
    }

    @AfterTest
    fun close() {
        pc.close()
        runner.join(3000)
        assertFalse(runner.isAlive, "연결이 끝나면 스레드도 끝나야 함")
    }

    private fun send(kind: Int, json: String) = pc.getOutputStream().writeFrame(Frame(kind, json.encodeToByteArray()))
    private fun receive() = pc.getInputStream().readFrame()
    private fun call() = calls.poll(3, TimeUnit.SECONDS)

    private fun state(): Event.State {
        val frame = receive()!!
        assertEquals(Kind.CONTROL, frame.kind)
        return assertIs<Event.State>(LinkJson.decodeFromString(Event.serializer(), frame.payload.decodeToString()))
    }

    private fun connect() {
        send(Kind.HELLO, """{"protocol":1,"role":"pc","name":"PC","app":"1"}""")
        assertEquals(Kind.HELLO, receive()?.kind)
        assertEquals(LinkInfo("PC", Route.USB), call())
    }

    private fun startCamera() {
        send(Kind.CONTROL, """{"t":"start","lens":"back","width":1280,"height":720,"fps":60,"bitrate":8000000}""")
        assertEquals(Command.Start("back", 1280, 720, 60, 8_000_000), call())
        assertTrue(state().streaming)
    }

    @Test
    fun refusesAnotherVersion() {
        send(Kind.HELLO, """{"protocol":2,"role":"pc","name":"PC","app":"9"}""")
        assertEquals(Kind.ERROR, receive()?.kind)
        runner.join(3000)
        assertFalse(runner.isAlive)
        assertNull(calls.poll())
    }

    @Test
    fun ignoresGarbageInsteadOfHello() {
        send(Kind.HELLO, "???")
        runner.join(3000)
        assertFalse(runner.isAlive)
        assertNull(calls.poll())
    }

    @Test
    fun answersPingAndIgnoresUnknownCommands() {
        connect()
        send(Kind.CONTROL, """{"t":"from_the_future"}""")
        pc.getOutputStream().writeFrame(Frame.ofLongs(Kind.PING, 42))
        val pong = receive()!!
        assertEquals(Kind.PONG, pong.kind)
        assertEquals(42, pong.u64(0))
        assertEquals(7, pong.u64(1))
    }

    @Test
    fun changesMadeOnThePhoneReachThePc() {
        connect()
        startCamera()
        hub.setZoomFromPhone(2f)
        assertEquals(Command.Set(zoom = 2f), call())
        assertEquals(2f, state().zoom)

        // 전면은 30fps까지만 지원하지만, 돌아올 때를 위해 PC가 요청한 60을 유지함.
        hub.switchLens(front)
        assertEquals(Command.Start("front", 1280, 720, 60, 8_000_000), call())
        assertEquals("front", state().lens)
        hub.switchLens(back)
        assertEquals(Command.Start("back", 1280, 720, 60, 8_000_000), call())
        assertEquals("back", state().lens)

        hub.stopFromPhone()
        assertEquals("stop", call())
        assertEquals(StopReason.STOPPED_ON_PHONE, state().reason)
    }

    @Test
    fun zoomFromThePcIsShownOnThePhone() {
        connect()
        startCamera()
        assertEquals(1f, states.poll(3, TimeUnit.SECONDS)?.zoom)
        send(Kind.CONTROL, """{"t":"set","zoom":3.0}""")
        assertEquals(3f, states.poll(3, TimeUnit.SECONDS)?.zoom)
    }

    @Test
    fun disconnectStopsTheCameraEvenWhenThePcStoppedReading() {
        connect()
        startCamera()
        val big = ByteBuffer.wrap(ByteArray(6 * 1024 * 1024))
        repeat(3) { sink!!.frame(it.toLong(), true, big.duplicate()) }
        pc.close()
        runner.join(3000)
        assertFalse(runner.isAlive)
        assertEquals("stop", generateSequence(::call).first { it is String })
    }
}
