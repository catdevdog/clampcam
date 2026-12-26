package app.clampcam

import android.content.Context
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.media.MediaCodec
import android.os.Build
import android.util.Log
import android.util.Range
import android.util.Size
import app.clampcam.link.Lens

/** 폰이 다른 앱에 공개한 카메라 하나. */
class LensInfo(val cameraId: String, val lens: Lens, val traits: CameraCharacteristics) {
    val front get() = lens.facing == "front"
    val sensorDegrees get() = traits[CameraCharacteristics.SENSOR_ORIENTATION] ?: 0
    val sizes get() = lens.sizes.map { (w, h) -> Size(w, h) }

    /** 요청한 크기, 없으면 그보다 작은 것 중 가장 큰 크기. */
    fun closestSize(width: Int, height: Int): Size =
        sizes.filter { it.width <= width && it.height <= height }.maxByOrNull { it.width * it.height } ?: sizes.last()

    /** 프레임 간격이 일정하도록 [fps]로 고정된 범위를 우선 사용. */
    fun fpsRange(fps: Int): Range<Int>? =
        traits[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES]
            ?.filter { it.upper == fps }
            ?.maxByOrNull { it.lower }
}

private val OUTPUT_SIZES = listOf(Size(1920, 1080), Size(1280, 720))

/** 후면과 전면 카메라. 초광각과 망원은 Android 11 이상에서 줌 배율로 선택됨. */
fun findLenses(context: Context): List<LensInfo> = try {
    readLenses(context)
} catch (e: CameraAccessException) {
    Log.w("Clampcam", "카메라 정보를 읽을 수 없음", e)
    emptyList()
}

private fun readLenses(context: Context): List<LensInfo> {
    val manager = context.getSystemService(CameraManager::class.java)
    val all = manager.cameraIdList.map { it to manager.getCameraCharacteristics(it) }
    return listOf(
        "back" to CameraCharacteristics.LENS_FACING_BACK,
        "front" to CameraCharacteristics.LENS_FACING_FRONT,
    ).mapNotNull { (name, facing) ->
        // 같은 방향이면 제조사가 기본으로 정한 카메라가 먼저 나옴.
        val (id, traits) = all.firstOrNull { it.second[CameraCharacteristics.LENS_FACING] == facing }
            ?: return@mapNotNull null
        val map = traits[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP] ?: return@mapNotNull null
        val available = map.getOutputSizes(MediaCodec::class.java).orEmpty().toSet()
        val sizes = OUTPUT_SIZES.filter { it in available }.ifEmpty { return@mapNotNull null }
        val sensorLimit = map.getOutputMinFrameDuration(MediaCodec::class.java, sizes.first())
            .takeIf { it > 0 }?.let { (1_000_000_000.0 / it + 0.5).toInt() } ?: 30
        val maxFps = traits[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES].orEmpty()
            .map { it.upper }.filter { it <= minOf(sensorLimit, 60) }.maxOrNull() ?: 30
        val zoom = zoomRange(traits)
        val evStep = traits[CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP]?.toFloat() ?: 0f
        val ev = traits[CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE] ?: Range(0, 0)
        val focusModes = traits[CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES] ?: IntArray(0)
        LensInfo(
            id,
            Lens(
                id = name,
                facing = name,
                zoomMin = zoom.lower,
                zoomMax = zoom.upper,
                sizes = sizes.map { listOf(it.width, it.height) },
                maxFps = maxFps,
                torch = traits[CameraCharacteristics.FLASH_INFO_AVAILABLE] == true,
                evMin = ev.lower * evStep,
                evMax = ev.upper * evStep,
                focusLock = CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO in focusModes,
                wbLock = traits[CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE] == true,
            ),
            traits,
        )
    }
}

private fun zoomRange(traits: CameraCharacteristics): Range<Float> {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        traits[CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE]?.let { return it }
    }
    return Range(1f, traits[CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM] ?: 1f)
}
