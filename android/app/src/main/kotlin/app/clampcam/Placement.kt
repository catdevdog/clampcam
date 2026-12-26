package app.clampcam

import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sin

/**
 * 카메라 영상을 바로 세워 출력 화면에 꽉 차게 놓을 때 네 꼭짓점의 위치(-1..1, y는 위쪽이 +).
 *
 * 순서는 왼쪽 아래, 오른쪽 아래, 왼쪽 위, 오른쪽 위. 넘치는 부분은 잘림.
 *
 * @param imageWidth 기기를 기본 방향으로 들었을 때의 영상 크기
 * @param degrees 기기가 기본 방향에서 시계 방향으로 돌아간 각도
 * @param flip 돌린 뒤 좌우를 바꿈. 시스템이 거울상으로 주는 전면 카메라를 원래대로 되돌릴 때 사용
 */
fun placeImage(
    imageWidth: Int,
    imageHeight: Int,
    outWidth: Int,
    outHeight: Int,
    degrees: Int,
    flip: Boolean = false,
): FloatArray {
    val sideways = degrees % 180 != 0
    val turnedWidth = if (sideways) imageHeight else imageWidth
    val turnedHeight = if (sideways) imageWidth else imageHeight
    val scale = max(outWidth.toFloat() / turnedWidth, outHeight.toFloat() / turnedHeight)
    val angle = Math.toRadians(degrees.toDouble())
    val c = cos(angle).toFloat()
    val s = sin(angle).toFloat()

    val result = FloatArray(8)
    for (i in 0..3) {
        val x = (if (i % 2 == 0) -1 else 1) * imageWidth * scale
        val y = (if (i < 2) -1 else 1) * imageHeight * scale
        result[i * 2] = (x * c + y * s) / outWidth * (if (flip) -1 else 1)
        result[i * 2 + 1] = (-x * s + y * c) / outHeight
    }
    return result
}

/** 기울기 센서 값을 0, 90, 180, 270 중 하나로. 경계에서 흔들리지 않게 60도 넘게 벗어나야 바꿈. */
fun snapRotation(current: Int, sensorDegrees: Int): Int {
    if (sensorDegrees < 0) return current // 바닥에 눕힌 상태라 방향을 알 수 없음.
    val away = Math.floorMod(sensorDegrees - current + 180, 360) - 180
    if (away in -60..60) return current
    return Math.floorMod((sensorDegrees + 45) / 90 * 90, 360)
}
