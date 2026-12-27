package app.clampcam.link

import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import kotlin.concurrent.thread
import kotlinx.serialization.SerializationException

/** PC와의 연결 하나. */
class PhoneSession(
    private val input: InputStream,
    private val output: OutputStream,
    private val hello: PhoneHello,
    private val route: Route,
    private val hub: PhoneHub,
    private val clockUs: () -> Long,
    /** 인증서로 확인한 PC. 케이블 연결이면 null이고, PC가 HELLO에 적은 값을 씀. */
    private val pcId: String? = null,
    /** PC가 등록만 하고 끊는 연결일 때 호출됨. */
    private val onPair: (PcHello) -> Unit = {},
    /** 막혀 있는 읽기와 쓰기를 모두 풀어야 함. */
    val disconnect: () -> Unit,
) {
    private val queue = SendQueue(onOverflow = ::onOverflow)

    @Volatile
    private var bitrate: BitrateControl? = null

    /** 연결이 끝날 때까지 돌아오지 않음. 소켓은 호출한 쪽에서 닫음. */
    fun run() {
        if (!handshake()) return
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
            hub.leave(this)
            queue.close()
            disconnect()
            writer.join()
        }
    }

    internal fun start(command: Command.Start) {
        bitrate = BitrateControl(command.bitrate)
        hub.start(this, command)
    }

    internal fun state(state: Event.State) {
        if (!state.streaming) queue.clearVideo()
        send(state)
    }

    /** HELLO보다 먼저 불려도 그 뒤에 나감. */
    internal fun battery(battery: Event.Battery) = send(battery)

    internal fun config(bytes: ByteArray) = queue.config(bytes)

    internal fun frame(capturedUs: Long, keyframe: Boolean, data: ByteBuffer) {
        queue.video(Frame.video(capturedUs, keyframe, data))
        bitrate?.onFrame(clockUs())?.let { hub.setBitrate(this, it) }
    }

    /** 이어서 쓸 연결이면 true. */
    private fun handshake(): Boolean = try {
        val frame = input.readFrame()
        if (frame == null || frame.kind != Kind.HELLO) {
            false
        } else {
            val pc = LinkJson.decodeFromString(PcHello.serializer(), frame.payload.decodeToString())
            when {
                pc.protocol != PROTOCOL_VERSION -> refuse("version", "protocol $PROTOCOL_VERSION required")
                pc.pair == true -> {
                    greet()
                    onPair(pc)
                    // PC가 확인을 마치고 끊을 때까지 기다림.
                    while (input.readFrame() != null) Unit
                    false
                }
                hub.join(this, pcId ?: pc.id.orEmpty(), LinkInfo(pc.name, route)) -> {
                    greet()
                    true
                }
                else -> refuse("busy", "connected to another PC")
            }
        }
    } catch (_: IOException) {
        hub.leave(this)
        false
    } catch (_: SerializationException) {
        false
    }

    private fun greet() = output.writeFrame(
        jsonFrame(Kind.HELLO, LinkJson.encodeToString(PhoneHello.serializer(), hello)),
    )

    private fun refuse(code: String, message: String): Boolean {
        val error = ErrorMessage(code, message)
        output.writeFrame(jsonFrame(Kind.ERROR, LinkJson.encodeToString(ErrorMessage.serializer(), error)))
        return false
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
                    is Command.Set -> hub.set(this, command)
                    Command.Keyframe -> hub.requestKeyframe(this)
                    Command.Stop -> hub.stop(this)
                }
            }
        }
    }

    private fun onOverflow() {
        hub.requestKeyframe(this)
        bitrate?.onOverflow(clockUs())?.let { hub.setBitrate(this, it) }
    }

    private fun send(event: Event) =
        queue.control(jsonFrame(Kind.CONTROL, LinkJson.encodeToString(Event.serializer(), event)))

    private fun jsonFrame(kind: Int, json: String) = Frame(kind, json.encodeToByteArray())
}
