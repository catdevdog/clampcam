package app.clampcam.link

import java.nio.ByteBuffer
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SendQueueTest {
    private var overflows = 0
    private val queue = SendQueue(capacity = 2, maxInFlight = 3) { overflows++ }

    private fun offer(at: Long, key: Boolean = false) =
        queue.video(Frame.video(at, key, ByteBuffer.wrap(byteArrayOf(at.toByte()))))

    /** 지금 보낼 수 있는 프레임. 영상은 촬영 시각, 나머지는 종류를 음수로 표시. */
    private fun drain(): List<Long> {
        val end = Frame(99, byteArrayOf())
        val result = mutableListOf<Long>()
        // 제어 프레임이 먼저 나오므로, 기다리게 되면 표시용 프레임으로 깨움.
        val waker = thread {
            Thread.sleep(100)
            queue.control(end)
        }
        while (true) {
            val f = queue.take()!!
            if (f === end) break
            result += if (f.kind == Kind.VIDEO) f.u64() else -f.kind.toLong()
        }
        waker.join()
        return result
    }

    @Test
    fun startsWithConfigThenKeyframe() {
        queue.config(byteArrayOf(1))
        offer(1)
        offer(2, key = true)
        offer(3)
        assertEquals(listOf(-Kind.VIDEO_CONFIG.toLong(), 2, 3), drain())
        assertEquals(0, overflows)
        assertEquals(1, queue.dropped)
    }

    @Test
    fun overflowDropsUntilTheNextKeyframe() {
        offer(1, key = true)
        offer(2)
        offer(3)
        assertEquals(1, overflows)
        offer(4)
        offer(5, key = true)
        offer(6)
        assertEquals(1, overflows)
        assertEquals(listOf(5L, 6L), drain())
        assertEquals(4, queue.dropped)
    }

    @Test
    fun aKeyframeThatArrivesWhenFullReplacesTheBacklog() {
        offer(1, key = true)
        offer(2)
        offer(3, key = true)
        assertEquals(listOf(3L), drain())
        assertEquals(1, overflows)
    }

    @Test
    fun waitsForAcksInsteadOfFillingBuffers() {
        offer(1, key = true)
        offer(2)
        assertEquals(listOf(1L, 2L), drain())
        offer(3)
        offer(4)
        assertEquals(listOf(3L), drain())
        queue.acked(2)
        assertEquals(listOf(4L), drain())
    }

    @Test
    fun controlIsNotHeldBackByVideo() {
        offer(1, key = true)
        offer(2)
        drain()
        offer(3)
        drain()
        offer(4)
        queue.control(Frame(Kind.PONG, ByteArray(16)))
        assertEquals(listOf(-Kind.PONG.toLong()), drain())
    }

    @Test
    fun aNewEncoderDiscardsOldFrames() {
        offer(1, key = true)
        queue.config(byteArrayOf(1))
        offer(2)
        offer(3, key = true)
        assertEquals(listOf(-Kind.VIDEO_CONFIG.toLong(), 3), drain())
    }

    @Test
    fun closeReleasesTheWriter() {
        var result: Frame? = Frame(1, byteArrayOf())
        val t = thread { result = queue.take() }
        queue.close()
        t.join(1000)
        assertTrue(!t.isAlive)
        assertNull(result)
    }

    @Test
    fun bitrateFallsOncePerSecondAndRecovers() {
        val s = 1_000_000L
        val b = BitrateControl(8_000_000)
        assertNull(b.onFrame(0))
        assertEquals(5_600_000, b.onOverflow(0))
        assertNull(b.onOverflow(s / 2))
        assertEquals(3_920_000, b.onOverflow(s))
        assertNull(b.onFrame(10 * s))
        assertEquals(4_508_000, b.onFrame(11 * s))
        assertNull(b.onFrame(12 * s))
        repeat(20) { b.onFrame((21L + it * 10) * s) }
        assertEquals(8_000_000, b.current)
        repeat(20) { b.onOverflow((1000L + it) * s) }
        assertEquals(1_000_000, b.current)
    }
}
