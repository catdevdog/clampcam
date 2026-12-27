package app.clampcam

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Rect
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.util.Size
import android.view.OrientationEventListener
import android.view.Surface
import app.clampcam.link.Camera
import app.clampcam.link.Command
import app.clampcam.link.Event
import app.clampcam.link.StopReason
import app.clampcam.link.VideoSink
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.roundToInt

private const val TAG = "Clampcam"

/** Camera2로 찍고 하드웨어 H.264로 인코딩. */
class CameraEngine(private val context: Context) : Camera {
    private val manager = context.getSystemService(CameraManager::class.java)

    private val cameraThread = HandlerThread("clampcam-camera").apply { start() }
    private val handler = Handler(cameraThread.looper)

    // 인코더가 입력을 비울 때까지 카메라 스레드가 멈출 수 있어, 출력은 다른 스레드에서 꺼냄.
    private val encoderThread = HandlerThread("clampcam-encoder").apply { start() }
    private val encoderHandler = Handler(encoderThread.looper)

    val lenses: List<LensInfo> = findLenses(context)

    // 아래 값은 카메라 스레드에서만 바꿈.
    @Volatile
    private var run: Run? = null
    private var settings = Command.Set()
    private var preview: Surface? = null
    private var previewSize = Size(1, 1)
    private var rotation = 0

    private val orientation = object : OrientationEventListener(context) {
        override fun onOrientationChanged(degrees: Int) {
            handler.post {
                rotation = snapRotation(rotation, degrees)
                run?.pipe?.rotation = rotation
            }
        }
    }

    override fun start(request: Command.Start, sink: VideoSink) {
        handler.post {
            closeRun()
            val info = lenses.find { it.lens.id == request.lens } ?: lenses.firstOrNull()
            if (info == null) {
                sink.state(Event.State(false, request.lens, reason = StopReason.CAMERA_ERROR))
                return@post
            }
            // 초점과 색감은 카메라가 자리를 잡은 뒤에 고정해야 하므로, 새로 열 때는 풀어 둠.
            settings = Command.Set(ev = settings.ev?.coerceIn(info.lens.evMin, info.lens.evMax))
            val next = Run(info, request, sink)
            run = next
            orientation.enable()
            next.guard { next.open() }
        }
    }

    override fun stop() {
        handler.post { closeRun() }
    }

    override fun set(change: Command.Set) {
        handler.post {
            val before = settings
            settings = Command.Set(
                zoom = change.zoom ?: before.zoom,
                ev = change.ev ?: before.ev,
                focusLock = change.focusLock ?: before.focusLock,
                wbLock = change.wbLock ?: before.wbLock,
                torch = change.torch ?: before.torch,
            )
            val current = run ?: return@post
            current.guard {
                if (settings.focusLock != before.focusLock) current.triggerFocus(settings.focusLock == true)
                current.apply(settings)
            }
        }
    }

    override fun requestKeyframe() = tuneEncoder(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)

    override fun setBitrate(bps: Int) = tuneEncoder(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, bps)

    private fun tuneEncoder(key: String, value: Int) {
        val work = Runnable {
            val codec = run?.codec ?: return@Runnable
            println("Diag tune $key")
            runCatching { codec.setParameters(Bundle().apply { putInt(key, value) }) }
        }
        if (android.util.Log.isLoggable("ClampFront", android.util.Log.DEBUG)) handler.postAtFrontOfQueue(work) else handler.post(work)
    }

    /** 폰 화면에 그릴 곳. null이면 돌아온 뒤에는 이전 화면을 쓰지 않음. */
    fun setPreview(surface: Surface?, size: Size = Size(1, 1)) {
        val done = CountDownLatch(1)
        handler.post {
            preview = surface
            previewSize = size
            runCatching { run?.pipe?.setPreview(surface, size) }
            done.countDown()
        }
        // 화면이 사라지기 전에 그리기를 멈춰야 함.
        if (surface == null) done.await(500, TimeUnit.MILLISECONDS)
    }

    fun release() {
        handler.post {
            closeRun()
            encoderThread.quitSafely()
            cameraThread.quitSafely()
        }
    }

    private fun closeRun() {
        orientation.disable()
        val old = run ?: return
        run = null
        old.close()
    }

    /** 시작부터 정지까지. 늦게 도착한 콜백은 [active]로 걸러 냄. */
    private inner class Run(val info: LensInfo, val request: Command.Start, val sink: VideoSink) {
        var codec: MediaCodec? = null
        var pipe: GlPipe? = null
        private var encoderInput: Surface? = null
        private var device: CameraDevice? = null
        private var session: CameraCaptureSession? = null

        private val size = info.closestSize(request.width, request.height)
        private val fps = minOf(request.fps, info.lens.maxFps)
        private val active get() = run === this

        /** 출력을 읽는 중에 인코더를 멈추면 읽던 메모리가 사라짐. 둘이 겹치지 않게 함. */
        private val outputLock = Any()
        private var closed = false

        fun guard(block: () -> Unit) {
            try {
                block()
            } catch (e: SecurityException) {
                fail(StopReason.PERMISSION, e)
            } catch (e: CameraAccessException) {
                val busy = e.reason == CameraAccessException.CAMERA_IN_USE ||
                    e.reason == CameraAccessException.MAX_CAMERAS_IN_USE
                fail(if (busy) StopReason.CAMERA_IN_USE else StopReason.CAMERA_ERROR, e)
            } catch (e: IOException) {
                fail(StopReason.CAMERA_ERROR, e) // 인코더를 만들 수 없음.
            } catch (e: RuntimeException) {
                fail(StopReason.CAMERA_ERROR, e)
            }
        }

        private fun fail(reason: String, cause: Exception?) {
            if (!active) return
            Log.w(TAG, "카메라 중단: $reason", cause)
            closeRun()
            sink.state(Event.State(false, info.lens.id, reason = reason))
        }

        @SuppressLint("MissingPermission") // SecurityException은 guard에서 처리.
        fun open() {
            val encoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            codec = encoder
            encoder.setCallback(EncoderCallback(), encoderHandler)
            encoder.configure(format(encoder), null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            val input = encoder.createInputSurface()
            encoderInput = input
            encoder.start()
            val onError = { e: RuntimeException -> fail(StopReason.CAMERA_ERROR, e) }
            pipe = GlPipe(input, size, size, info.sensorDegrees, info.front, handler, onError).also {
                it.rotation = rotation
                preview?.let { surface -> it.setPreview(surface, previewSize) }
            }
            manager.openCamera(info.cameraId, DeviceCallback(), handler)
        }

        private fun format(encoder: MediaCodec) =
            MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.width, size.height).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                // 정하지 않으면 기기마다 달라 PC에서 색이 틀어짐.
                setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
                setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
                setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
                setInteger(MediaFormat.KEY_BIT_RATE, request.bitrate)
                setInteger(MediaFormat.KEY_FRAME_RATE, fps)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
                setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
                setInteger(MediaFormat.KEY_LATENCY, 1)
                setInteger(MediaFormat.KEY_PRIORITY, 0)
                val limits = encoder.codecInfo.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
                    .encoderCapabilities
                val cbr = MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR
                if (limits.isBitrateModeSupported(cbr)) setInteger(MediaFormat.KEY_BITRATE_MODE, cbr)
            }

        fun apply(settings: Command.Set) {
            session?.setRepeatingRequest(build(settings) ?: return, null, handler)
        }

        /** 지금 초점에서 고정하거나, 다시 자동으로 맞춤. */
        fun triggerFocus(lock: Boolean) {
            val trigger = if (lock) CaptureRequest.CONTROL_AF_TRIGGER_START else CaptureRequest.CONTROL_AF_TRIGGER_CANCEL
            val request = build(settings) { set(CaptureRequest.CONTROL_AF_TRIGGER, trigger) } ?: return
            session?.capture(request, null, handler)
        }

        private fun build(settings: Command.Set, extra: CaptureRequest.Builder.() -> Unit = {}): CaptureRequest? {
            val builder = device?.createCaptureRequest(CameraDevice.TEMPLATE_RECORD) ?: return null
            builder.addTarget(pipe?.input ?: return null)
            info.fpsRange(fps)?.let { builder[CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE] = it }
            builder[CaptureRequest.CONTROL_AWB_LOCK] = settings.wbLock == true
            if (info.lens.torch) {
                val on = settings.torch == true
                builder[CaptureRequest.FLASH_MODE] =
                    if (on) CameraMetadata.FLASH_MODE_TORCH else CameraMetadata.FLASH_MODE_OFF
            }
            val step = info.traits[CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP]?.toFloat() ?: 0f
            val range = info.traits[CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE]
            if (step > 0 && range != null) {
                builder[CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION] =
                    range.clamp(((settings.ev ?: 0f) / step).roundToInt())
            }
            setZoom(builder, (settings.zoom ?: 1f).coerceIn(info.lens.zoomMin, info.lens.zoomMax))
            builder.extra()
            return builder.build()
        }

        private fun setZoom(builder: CaptureRequest.Builder, zoom: Float) {
            val hasRatio = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                info.traits[CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE] != null
            if (hasRatio) {
                builder[CaptureRequest.CONTROL_ZOOM_RATIO] = zoom
                return
            }
            val sensor = info.traits[CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE] ?: return
            val w = (sensor.width() / zoom / 2).toInt()
            val h = (sensor.height() / zoom / 2).toInt()
            val (cx, cy) = sensor.width() / 2 to sensor.height() / 2
            builder[CaptureRequest.SCALER_CROP_REGION] = Rect(cx - w, cy - h, cx + w, cy + h)
        }

        fun close() {
            synchronized(outputLock) { closed = true }
            runCatching { session?.close() }
            runCatching { device?.close() }
            runCatching { pipe?.release() }
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            encoderInput?.release()
        }

        private inner class DeviceCallback : CameraDevice.StateCallback() {
            override fun onOpened(camera: CameraDevice) {
                if (!active) return camera.close()
                device = camera
                guard {
                    val output = OutputConfiguration(pipe!!.input)
                    camera.createCaptureSession(
                        SessionConfiguration(
                            SessionConfiguration.SESSION_REGULAR,
                            listOf(output),
                            { handler.post(it) },
                            SessionCallback(),
                        ),
                    )
                }
            }

            override fun onDisconnected(camera: CameraDevice) = lost(camera, StopReason.CAMERA_IN_USE)

            override fun onError(camera: CameraDevice, error: Int) {
                val busy = error == ERROR_CAMERA_IN_USE || error == ERROR_MAX_CAMERAS_IN_USE
                lost(camera, if (busy) StopReason.CAMERA_IN_USE else StopReason.CAMERA_ERROR)
            }

            private fun lost(camera: CameraDevice, reason: String) {
                camera.close()
                fail(reason, null)
            }
        }

        private inner class SessionCallback : CameraCaptureSession.StateCallback() {
            override fun onConfigured(created: CameraCaptureSession) {
                if (!active) return
                session = created
                guard {
                    apply(settings)
                    sink.state(Event.State(true, info.lens.id, size.width, size.height, fps, ev = settings.ev ?: 0f))
                }
            }

            override fun onConfigureFailed(created: CameraCaptureSession) = fail(StopReason.CAMERA_ERROR, null)
        }

        private inner class EncoderCallback : MediaCodec.Callback() {
            override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) =
                synchronized(outputLock) { if (!closed) send(codec, index, info) }

            private fun send(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
                try {
                    val buffer = codec.getOutputBuffer(index) ?: return
                    buffer.position(info.offset).limit(info.offset + info.size)
                    when {
                        info.size == 0 -> {}
                        info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0 ->
                            sink.config(ByteArray(info.size).also(buffer::get))
                        else -> {
                            val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                            println("Diag enc key=$key size=${info.size}")
                            sink.frame(info.presentationTimeUs, key, buffer)
                        }
                    }
                    codec.releaseOutputBuffer(index, false)
                } catch (_: IllegalStateException) {
                    // 인코더 오류. 자세한 내용은 onError로 옴.
                }
            }

            override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) {
                handler.post { fail(StopReason.CAMERA_ERROR, e) }
            }

            override fun onInputBufferAvailable(codec: MediaCodec, index: Int) = Unit
            override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) = Unit
        }
    }
}
