package app.clampcam.link

import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import kotlin.concurrent.thread
import kotlinx.serialization.SerializationException

/** 카메라와 인코더. 여러 스레드에서 호출될 수 있음. */
interface Camera {
    /** 이미 찍고 있으면 새 설정으로 다시 시작. 결과는 [VideoSink.state]로 알림. */
    fun start(request: Command.Start, sink: VideoSink)
    fun stop()
    fun set(change: Command.Set)
    fun requestKeyframe()
    fun setBitrate(bps: Int)
}

interface VideoSink {
    fun state(state: Event.State)
    fun config(bytes: ByteArray)
    fun frame(capturedUs: Long, keyframe: Boolean, data: ByteBuffer)
}

/** PC와의 연결 하나. */
class PhoneSession(
    private val input: InputStream,
    private val output: OutputStream,
    private val hello: PhoneHello,
    private val camera: Camera,
    private val clockUs: () -> Long,
    private val listener: Listener,
    /** 막혀 있는 읽기와 쓰기를 모두 풀어야 함. */
    private val disconnect: () -> Unit,
) {
    interface Listener {
        fun onConnected(pcName: String)
        fun onState(state: Event.State)
    }

    private val queue = SendQueue(onOverflow = ::onOverflow)

    @Volatile
    private var bitrate: BitrateControl? = null

    @Volatile
    private var request: Command.Start? = null

    @Volatile
    private var last = Event.State(streaming = false, lens = "")

    private val sink = object : VideoSink {
        override fun state(state: Event.State) {
            if (!state.streaming) queue.clearVideo()
            last = state
            sendJson(Kind.CONTROL, LinkJson.encodeToString(Event.serializer(), state))
            listener.onState(state)
        }

        override fun config(bytes: ByteArray) = queue.config(bytes)

        override fun frame(capturedUs: Long, keyframe: Boolean, data: ByteBuffer) {
            queue.video(Frame.video(capturedUs, keyframe, data))
            bitrate?.onFrame(clockUs())?.let(camera::setBitrate)
        }
    }

    /** 연결이 끝날 때까지 돌아오지 않음. 소켓은 호출한 쪽에서 닫음. */
    fun run() {
        val pc = handshake() ?: return
        listener.onConnected(pc.name)
        val writer = thread(name = "clampcam-send") {
            try {
                while (true) output.writeFrame(queue.take() ?: break)
            } catch (_: IOException) {
                // 읽는 쪽도 곧 끊김을 알아챔.
            }
        }
        try {
            while (true) handle(input.readFrame() ?: break)
        } catch (_: IOException) {
            // 케이블 분리 등.
        } finally {
            camera.stop()
            queue.close()
            disconnect()
            writer.join()
        }
    }

    /** 폰 화면에서 송출을 멈춤. */
    fun stopFromPhone() {
        val lens = request?.lens ?: return
        camera.stop()
        sink.state(Event.State(streaming = false, lens = lens, reason = StopReason.STOPPED_ON_PHONE))
    }

    /** 폰 화면에서 렌즈를 바꿈. */
    fun switchLens(lens: Lens) {
        val current = request ?: return
        // 렌즈가 못 내는 fps는 카메라가 낮춤. 여기서 낮추면 원래 렌즈로 돌아와도 낮은 채로 남음.
        start(current.copy(lens = lens.id))
    }

    /** 폰 화면에서 배율을 바꿈. */
    fun setZoomFromPhone(zoom: Float) {
        camera.set(Command.Set(zoom = zoom))
        sink.state(last.copy(zoom = zoom))
    }

    private fun start(command: Command.Start) {
        request = command
        bitrate = BitrateControl(command.bitrate)
        camera.start(command, sink)
    }

    private fun handshake(): PcHello? = try {
        val frame = input.readFrame()
        if (frame == null || frame.kind != Kind.HELLO) {
            null
        } else {
            val pc = LinkJson.decodeFromString(PcHello.serializer(), frame.payload.decodeToString())
            if (pc.protocol == PROTOCOL_VERSION) {
                output.writeFrame(jsonFrame(Kind.HELLO, LinkJson.encodeToString(PhoneHello.serializer(), hello)))
                pc
            } else {
                val error = ErrorMessage("version", "protocol $PROTOCOL_VERSION required")
                output.writeFrame(jsonFrame(Kind.ERROR, LinkJson.encodeToString(ErrorMessage.serializer(), error)))
                null
            }
        }
    } catch (_: IOException) {
        null
    } catch (_: SerializationException) {
        null
    }

    private fun handle(frame: Frame) {
        when (frame.kind) {
            Kind.PING -> queue.control(Frame.ofLongs(Kind.PONG, frame.u64(), clockUs()))
            Kind.ACK -> queue.acked(frame.u64())
            Kind.CONTROL -> {
                val command = try {
                    LinkJson.decodeFromString(Command.serializer(), frame.payload.decodeToString())
                } catch (_: SerializationException) {
                    return // 새 버전 PC가 보낸 모르는 명령.
                }
                when (command) {
                    is Command.Start -> start(command)
                    is Command.Set -> {
                        camera.set(command)
                        command.zoom?.let {
                            last = last.copy(zoom = it)
                            listener.onState(last)
                        }
                    }
                    Command.Keyframe -> camera.requestKeyframe()
                    Command.Stop -> {
                        camera.stop()
                        sink.state(Event.State(streaming = false, lens = request?.lens.orEmpty()))
                    }
                }
            }
        }
    }

    private fun onOverflow() {
        camera.requestKeyframe()
        bitrate?.onOverflow(clockUs())?.let(camera::setBitrate)
    }

    private fun sendJson(kind: Int, json: String) = queue.control(jsonFrame(kind, json))

    private fun jsonFrame(kind: Int, json: String) = Frame(kind, json.encodeToByteArray())
}
