package app.clampcam.link

import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * 보낼 프레임의 대기열. 전송이 밀리면 영상을 버려 지연이 쌓이지 않게 함.
 *
 * 영상을 버린 뒤에는 다음 키프레임까지 계속 버림. 중간 프레임만 보내면 화면이 깨지기 때문.
 * [onOverflow]는 잠금 밖에서 호출됨.
 */
class SendQueue(
    private val capacity: Int = 2,
    private val maxInFlight: Int = 4,
    private val onOverflow: () -> Unit,
) {
    private val lock = ReentrantLock()
    private val changed = lock.newCondition()
    private val control = ArrayDeque<Frame>()
    private val video = ArrayDeque<Frame>()
    private val inFlight = ArrayDeque<Long>()
    private var config: Frame? = null
    private var needKeyframe = true
    private var closed = false

    /** 버린 영상 프레임 수. */
    var dropped = 0L
        private set

    fun control(frame: Frame) = lock.withLock {
        control += frame
        changed.signalAll()
    }

    /** 새 인코더가 시작됨. 이전 인코더의 프레임은 더 이상 쓸 수 없음. */
    fun config(bytes: ByteArray) = lock.withLock {
        clearVideo()
        config = Frame(Kind.VIDEO_CONFIG, bytes)
        changed.signalAll()
    }

    fun video(frame: Frame) {
        val overflow = lock.withLock {
            if (needKeyframe && !frame.isKeyframe) {
                dropped++
                println("Diag drop")
                return
            }
            val full = video.size >= capacity
            if (full) {
                dropped += video.size
                video.clear()
                println("Diag overflow inflight=${inFlight.size}")
            }
            needKeyframe = full && !frame.isKeyframe
            if (needKeyframe) dropped++ else video += frame
            changed.signalAll()
            full
        }
        if (overflow) onOverflow()
    }

    /** PC가 [capturedUs]까지 처리함. */
    fun acked(capturedUs: Long) = lock.withLock {
        while (inFlight.isNotEmpty() && inFlight.first() <= capturedUs) inFlight.removeFirst()
        changed.signalAll()
    }

    fun clearVideo() = lock.withLock {
        video.clear()
        config = null
        needKeyframe = true
    }

    /** 다음에 보낼 프레임. 없으면 기다림. 닫혔으면 null. */
    fun take(): Frame? = lock.withLock {
        while (!closed) {
            control.removeFirstOrNull()?.let { return it }
            config?.let {
                config = null
                return it
            }
            if (inFlight.size < maxInFlight) {
                video.removeFirstOrNull()?.let {
                    inFlight += it.u64()
                    println("Diag send")
                    return it
                }
            }
            changed.await()
        }
        null
    }

    fun close() = lock.withLock {
        closed = true
        changed.signalAll()
    }
}
