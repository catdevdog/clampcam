package app.clampcam.link

import java.io.DataInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer

const val PROTOCOL_VERSION = 1

object Kind {
    const val HELLO = 1
    const val CONTROL = 2
    const val VIDEO_CONFIG = 3
    const val VIDEO = 4
    const val PING = 5
    const val PONG = 6
    const val ERROR = 7
    const val ACK = 8
}

const val FLAG_KEYFRAME = 1

private const val HEADER_LEN = 8
private const val MAX_VIDEO_LEN = 8 * 1024 * 1024
private const val MAX_OTHER_LEN = 64 * 1024

/** 형식은 `protocol/PROTOCOL.md` 참고. */
class Frame(val kind: Int, val payload: ByteArray, val flags: Int = 0) {
    val isKeyframe get() = flags and FLAG_KEYFRAME != 0

    /** 본문 앞쪽의 [index]번째 u64. 짧으면 [IOException]. */
    fun u64(index: Int = 0): Long {
        if (payload.size < (index + 1) * 8) throw IOException("종류 $kind 프레임이 너무 짧음")
        return ByteBuffer.wrap(payload).getLong(index * 8)
    }

    companion object {
        fun video(capturedUs: Long, keyframe: Boolean, data: ByteBuffer): Frame {
            val payload = ByteArray(8 + data.remaining())
            ByteBuffer.wrap(payload).putLong(capturedUs).put(data)
            return Frame(Kind.VIDEO, payload, if (keyframe) FLAG_KEYFRAME else 0)
        }

        fun ofLongs(kind: Int, vararg values: Long): Frame {
            val buffer = ByteBuffer.allocate(values.size * 8)
            values.forEach(buffer::putLong)
            return Frame(kind, buffer.array())
        }
    }
}

private fun checkLength(kind: Int, length: Int) {
    val limit = if (kind == Kind.VIDEO) MAX_VIDEO_LEN else MAX_OTHER_LEN
    if (length !in 0..limit) throw IOException("프레임이 너무 큼 (종류 $kind)")
}

/** 헤더와 본문을 한 번에 씀. */
fun OutputStream.writeFrame(frame: Frame) {
    checkLength(frame.kind, frame.payload.size)
    val bytes = ByteBuffer.allocate(HEADER_LEN + frame.payload.size)
        .put(frame.kind.toByte())
        .put(frame.flags.toByte())
        .putShort(0)
        .putInt(frame.payload.size)
        .put(frame.payload)
    write(bytes.array())
    flush()
}

/** 프레임 경계에서 연결이 닫히면 null. */
fun InputStream.readFrame(): Frame? {
    val kind = read()
    if (kind < 0) return null
    val input = DataInputStream(this)
    val flags = input.readUnsignedByte()
    input.readUnsignedShort()
    val length = input.readInt()
    checkLength(kind, length)
    return Frame(kind, ByteArray(length).also(input::readFully), flags)
}
