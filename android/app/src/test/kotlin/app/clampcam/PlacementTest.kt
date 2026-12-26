package app.clampcam

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PlacementTest {
    /** 배치된 영상에서 영상의 위쪽과 오른쪽이 출력의 어느 방향인지. */
    private fun directions(q: FloatArray): Pair<String, String> {
        fun name(dx: Float, dy: Float) = when {
            abs(dx) > abs(dy) -> if (dx > 0) "오른쪽" else "왼쪽"
            else -> if (dy > 0) "위" else "아래"
        }
        return name(q[4] - q[0], q[5] - q[1]) to name(q[2] - q[0], q[3] - q[1])
    }

    private fun place(degrees: Int, flip: Boolean) = placeImage(1080, 1920, 1920, 1080, degrees, flip)

    /**
     * Android 문서의 회전 공식과 비교.
     * 후면은 기기가 돈 만큼 시계 방향, 전면은 반시계 방향으로 돌려야 바로 섬.
     */
    @Test
    fun backCameraIsUpright() {
        assertEquals("위" to "오른쪽", directions(place(0, false)))
        assertEquals("오른쪽" to "아래", directions(place(90, false)))
        assertEquals("아래" to "왼쪽", directions(place(180, false)))
        assertEquals("왼쪽" to "위", directions(place(270, false)))
    }

    @Test
    fun frontCameraIsUprightAndNotMirrored() {
        // 시스템은 전면 영상을 거울상으로 줌. 원래 영상의 오른쪽은 받은 영상의 왼쪽.
        fun original(degrees: Int): Pair<String, String> {
            val (up, right) = directions(place(degrees, true))
            val opposite = mapOf("위" to "아래", "아래" to "위", "왼쪽" to "오른쪽", "오른쪽" to "왼쪽")
            return up to opposite.getValue(right)
        }
        assertEquals("위" to "오른쪽", original(0))
        assertEquals("왼쪽" to "위", original(90))
        assertEquals("아래" to "왼쪽", original(180))
        assertEquals("오른쪽" to "아래", original(270))
    }

    @Test
    fun fillsTheOutputWithoutStretching() {
        for (degrees in listOf(0, 90, 180, 270)) for (flip in listOf(false, true)) {
            val q = place(degrees, flip)
            val xs = listOf(q[0], q[2], q[4], q[6])
            val ys = listOf(q[1], q[3], q[5], q[7])
            assertTrue(xs.min() <= -0.999f && xs.max() >= 0.999f && ys.min() <= -0.999f && ys.max() >= 0.999f)
            val width = (xs.max() - xs.min()) * 1920
            val height = (ys.max() - ys.min()) * 1080
            val expected = if (degrees % 180 == 0) 1080f / 1920 else 1920f / 1080
            assertEquals(expected, width / height, 0.001f)
        }
    }

    @Test
    fun rotationDoesNotFlickerAtTheBoundary() {
        assertEquals(0, snapRotation(0, 50))
        assertEquals(90, snapRotation(0, 65))
        assertEquals(90, snapRotation(90, 40))
        assertEquals(0, snapRotation(90, 25))
        assertEquals(270, snapRotation(0, 295))
        assertEquals(0, snapRotation(270, 340))
        assertEquals(0, snapRotation(0, 359))
        assertEquals(180, snapRotation(180, -1))
    }
}
