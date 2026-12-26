package app.clampcam

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.util.Size
import android.view.Surface
import android.view.SurfaceHolder
import app.clampcam.link.QrReader
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

private const val TAG = "Clampcam"

/** 카메라로 QR 코드를 읽음. 결과는 카메라 스레드에서 알림. */
class Scanner(context: Context, private val onRead: (String) -> Unit, private val onError: () -> Unit) {
    private val manager = context.getSystemService(CameraManager::class.java)
    private val lens = findLenses(context).firstOrNull()

    /** 미리보기 크기. 센서 방향 기준이라 항상 가로가 김. */
    val size: Size = lens?.traits?.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)?.let { map ->
        val shown = map.getOutputSizes(SurfaceHolder::class.java).orEmpty().toSet()
        // 화면 속 코드를 읽을 만큼 크고, 늦지 않게 처리할 만큼 작은 크기. 세로로 넓게 보이는 4:3을 우선 사용.
        map.getOutputSizes(ImageFormat.YUV_420_888).orEmpty()
            .filter { it in shown && it.width <= 1600 }
            .maxWithOrNull(compareBy({ it.width * 3 == it.height * 4 && it.width >= 1024 }, { it.width * it.height }))
    } ?: Size(640, 480)

    private val thread = HandlerThread("clampcam-scan").apply { start() }
    private val handler = Handler(thread.looper)
    private val qr = QrReader()

    // 아래 값은 카메라 스레드에서만 바꿈.
    private var camera: CameraDevice? = null
    private var reader: ImageReader? = null
    private var preview: Surface? = null
    private var opening = false
    private var closed = false
    private var traced = 0
    private val dump = context.getExternalFilesDir(null)?.let { java.io.File(it, "luma.bin") }

    /** 화면이 다시 만들어지면 다시 호출됨. null이면 돌아온 뒤에는 이전 화면을 쓰지 않음. */
    fun setPreview(surface: Surface?) {
        val done = CountDownLatch(1)
        handler.post {
            closeCamera()
            preview = surface
            // 여는 중이면 열린 뒤에 지금 화면을 씀.
            if (surface != null && !opening) guard(::open)
            done.countDown()
        }
        if (surface == null) done.await(1000, TimeUnit.MILLISECONDS)
    }

    fun close() {
        handler.post {
            closed = true
            preview = null
            closeCamera()
            // 여는 중에 스레드를 끝내면 나중에 열린 카메라를 닫을 수 없음.
            if (!opening) thread.quitSafely()
        }
    }

    private fun opened() {
        opening = false
        if (closed) thread.quitSafely()
    }

    // 스캔 버튼은 카메라 권한이 있을 때만 나옴. 그 사이에 권한이 사라지면 guard가 처리.
    @SuppressLint("MissingPermission")
    private fun open() {
        val id = lens?.cameraId ?: return onError()
        opening = true
        manager.openCamera(
            id,
            object : CameraDevice.StateCallback() {
                override fun onOpened(device: CameraDevice) {
                    opened()
                    // 여는 동안 화면이 사라졌을 수 있음.
                    if (preview == null) return device.close()
                    camera = device
                    guard { capture(device) }
                }

                override fun onDisconnected(device: CameraDevice) = fail(device)
                override fun onError(device: CameraDevice, error: Int) = fail(device)

                private fun fail(device: CameraDevice) {
                    opened()
                    device.close()
                    if (camera === device) camera = null
                    if (!closed) onError()
                }
            },
            handler,
        )
    }

    private fun capture(device: CameraDevice) {
        val shown = preview ?: return
        val images = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2)
        reader = images
        images.setOnImageAvailableListener(::read, handler)
        val outputs = listOf(shown, images.surface)
        val session = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) = guard {
                if (camera !== device) return@guard
                val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                outputs.forEach(request::addTarget)
                request.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                session.setRepeatingRequest(request.build(), null, handler)
            }

            override fun onConfigureFailed(session: CameraCaptureSession) {
                if (camera === device) onError()
            }
        }
        device.createCaptureSession(
            SessionConfiguration(
                SessionConfiguration.SESSION_REGULAR, outputs.map(::OutputConfiguration), { handler.post(it) }, session,
            ),
        )
    }

    private fun read(images: ImageReader) {
        // 닫은 뒤에도 이미 쌓인 알림은 실행됨.
        if (images !== reader) return
        val image = images.acquireLatestImage() ?: return
        val text = image.use {
            val plane = it.planes[0]
            val luma = ByteArray(plane.rowStride * it.height)
            // 마지막 줄은 rowStride보다 짧을 수 있음.
            plane.buffer.get(luma, 0, minOf(luma.size, plane.buffer.remaining()))
            val t0 = System.nanoTime()
            val r = qr.read(luma, plane.rowStride, it.width, it.height)
            Log.w(TAG, "TRACE ${it.width}x${it.height} stride ${plane.rowStride}/${plane.pixelStride} remaining ${plane.buffer.capacity()} min ${luma.minOf { b -> b.toInt() and 255 }} max ${luma.maxOf { b -> b.toInt() and 255 }} ${(System.nanoTime() - t0) / 1000000}ms $r")
            if (luma.maxOf { b -> b.toInt() and 255 } > 200 && traced++ == 40) dump?.writeBytes(luma)
            r
        }
        text?.let(onRead)
    }

    private fun closeCamera() {
        camera?.close()
        camera = null
        reader?.close()
        reader = null
    }

    private fun guard(block: () -> Unit) {
        try {
            block()
        } catch (e: CameraAccessException) {
            fail(e)
        } catch (e: RuntimeException) {
            // 권한이 사라졌거나, 카메라나 화면이 그 사이에 닫힘.
            fail(e)
        }
    }

    private fun fail(e: Exception) {
        Log.w(TAG, "QR 코드용 카메라를 쓸 수 없음", e)
        opening = false
        closeCamera()
        onError()
    }
}
