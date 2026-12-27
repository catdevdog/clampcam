package app.clampcam

import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLExt
import android.opengl.EGLSurface
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.os.Handler
import android.os.SystemClock
import android.util.Size
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import kotlin.math.abs

/**
 * 카메라 → 인코더, 폰 화면.
 *
 * 폰 화면이 꺼지거나 바뀌어도 카메라 세션을 다시 만들지 않으려고 GPU를 거침.
 * 모든 호출은 [handler]의 스레드에서 해야 함. 그리다가 실패하면 [onError]를 부름.
 */
class GlPipe(
    encoder: Surface,
    private val out: Size,
    camera: Size,
    sensorDegrees: Int,
    private val front: Boolean,
    handler: Handler,
    private val onError: (RuntimeException) -> Unit,
) {
    private val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
    private val config: EGLConfig
    private val context: EGLContext
    private val encoderTarget: EGLSurface
    private var previewTarget: EGLSurface? = null
    private var previewSize = Size(1, 1)

    private val program: Int
    private val texture: Int
    private val surfaceTexture: SurfaceTexture
    private val textureMatrix = FloatArray(16)
    private val corners = floatBuffer(8)
    private val textureCorners = floatBuffer(8).put(floatArrayOf(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f))
    private var lastStamp = 0L
    private var released = false

    /** 기기를 기본 방향으로 들었을 때의 영상 크기. */
    private val image = if (sensorDegrees % 180 == 0) camera else Size(camera.height, camera.width)

    /** 카메라가 그릴 곳. */
    val input: Surface

    /** 기기가 기본 방향에서 시계 방향으로 돌아간 각도. */
    var rotation = 0

    init {
        val version = IntArray(2)
        check(EGL14.eglInitialize(display, version, 0, version, 1)) { "EGL 초기화 실패" }
        val attributes = intArrayOf(
            EGL14.EGL_RED_SIZE, 8,
            EGL14.EGL_GREEN_SIZE, 8,
            EGL14.EGL_BLUE_SIZE, 8,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGLExt.EGL_RECORDABLE_ANDROID, 1,
            EGL14.EGL_NONE,
        )
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        EGL14.eglChooseConfig(display, attributes, 0, configs, 0, 1, count, 0)
        config = checkNotNull(configs[0]) { "EGL 설정 없음" }
        context = EGL14.eglCreateContext(
            display,
            config,
            EGL14.EGL_NO_CONTEXT,
            intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE),
            0,
        )
        encoderTarget = EGL14.eglCreateWindowSurface(display, config, encoder, intArrayOf(EGL14.EGL_NONE), 0)
        check(EGL14.eglMakeCurrent(display, encoderTarget, encoderTarget, context)) { "EGL 연결 실패" }

        program = buildProgram()
        texture = IntArray(1).also { GLES20.glGenTextures(1, it, 0) }[0]
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texture)
        for (filter in listOf(GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_TEXTURE_MAG_FILTER)) {
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, filter, GLES20.GL_LINEAR)
        }
        for (wrap in listOf(GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_TEXTURE_WRAP_T)) {
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, wrap, GLES20.GL_CLAMP_TO_EDGE)
        }
        surfaceTexture = SurfaceTexture(texture)
        surfaceTexture.setDefaultBufferSize(camera.width, camera.height)
        surfaceTexture.setOnFrameAvailableListener({ println("Diag cam"); onFrame() }, handler)
        input = Surface(surfaceTexture)
    }

    fun setPreview(surface: Surface?, size: Size) {
        previewTarget?.let {
            EGL14.eglMakeCurrent(display, encoderTarget, encoderTarget, context)
            EGL14.eglDestroySurface(display, it)
        }
        previewSize = size
        // 폰 화면이 그사이 사라졌으면 예외가 남. PC로 가는 영상은 계속 보냄.
        previewTarget = runCatching {
            surface?.let { EGL14.eglCreateWindowSurface(display, config, it, intArrayOf(EGL14.EGL_NONE), 0) }
        }.getOrNull()?.takeIf { it != EGL14.EGL_NO_SURFACE }
    }

    private fun onFrame() {
        // 해제하기 전에 도착한 알림은 리스너를 없애도 나중에 실행됨. 그때 그리면 앱이 종료됨.
        if (released) return
        try {
            draw()
        } catch (e: RuntimeException) {
            onError(e)
        }
    }

    private fun draw() {
        EGL14.eglMakeCurrent(display, encoderTarget, encoderTarget, context)
        surfaceTexture.updateTexImage()
        surfaceTexture.getTransformMatrix(textureMatrix)
        // PC에는 원래 모습 그대로, 폰 화면에는 거울처럼 보여 줌.
        drawImage(out, flip = front)
        EGLExt.eglPresentationTimeANDROID(display, encoderTarget, stamp())
        EGL14.eglSwapBuffers(display, encoderTarget)

        val preview = previewTarget ?: return
        EGL14.eglMakeCurrent(display, preview, preview, context)
        // 화면 주사율을 기다리느라 인코더로 가는 영상이 늦어지지 않게 함.
        EGL14.eglSwapInterval(display, 0)
        drawImage(previewSize, flip = false)
        EGL14.eglSwapBuffers(display, preview)
    }

    /**
     * 촬영 시각(ns)을 부팅 후 경과 시간으로 통일.
     *
     * 기기에 따라 카메라 시각의 기준이 달라, 현재 시각과 맞는 기준을 고름. 맞는 것이 없으면 현재 시각 사용.
     */
    private fun stamp(): Long {
        val now = SystemClock.elapsedRealtimeNanos()
        val raw = surfaceTexture.timestamp
        val candidates = longArrayOf(raw, raw + now - System.nanoTime())
        val captured = candidates.firstOrNull { abs(now - it) < 1_000_000_000L } ?: now
        // 인코더는 시각이 항상 늘어나야 함.
        lastStamp = maxOf(captured, lastStamp + 1_000)
        return lastStamp
    }

    private fun drawImage(target: Size, flip: Boolean) {
        corners.clear()
        corners.put(
            placeImage(image.width, image.height, target.width, target.height, rotation, flip),
        )
        GLES20.glViewport(0, 0, target.width, target.height)
        GLES20.glUseProgram(program)
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texture)
        val position = GLES20.glGetAttribLocation(program, "position")
        val coordinate = GLES20.glGetAttribLocation(program, "coordinate")
        GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(program, "matrix"), 1, false, textureMatrix, 0)
        GLES20.glEnableVertexAttribArray(position)
        GLES20.glVertexAttribPointer(position, 2, GLES20.GL_FLOAT, false, 0, corners.position(0))
        GLES20.glEnableVertexAttribArray(coordinate)
        GLES20.glVertexAttribPointer(coordinate, 2, GLES20.GL_FLOAT, false, 0, textureCorners.position(0))
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
    }

    fun release() {
        released = true
        surfaceTexture.setOnFrameAvailableListener(null)
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        previewTarget?.let { EGL14.eglDestroySurface(display, it) }
        EGL14.eglDestroySurface(display, encoderTarget)
        EGL14.eglDestroyContext(display, context)
        input.release()
        surfaceTexture.release()
    }

    private companion object {
        const val VERTEX = """
            attribute vec4 position;
            attribute vec4 coordinate;
            uniform mat4 matrix;
            varying vec2 at;
            void main() {
                gl_Position = position;
                at = (matrix * coordinate).xy;
            }"""

        const val FRAGMENT = """
            #extension GL_OES_EGL_image_external : require
            precision mediump float;
            uniform samplerExternalOES image;
            varying vec2 at;
            void main() {
                gl_FragColor = texture2D(image, at);
            }"""

        fun floatBuffer(size: Int): FloatBuffer =
            ByteBuffer.allocateDirect(size * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

        fun buildProgram(): Int {
            val program = GLES20.glCreateProgram()
            for ((type, source) in listOf(GLES20.GL_VERTEX_SHADER to VERTEX, GLES20.GL_FRAGMENT_SHADER to FRAGMENT)) {
                val shader = GLES20.glCreateShader(type)
                GLES20.glShaderSource(shader, source.trim())
                GLES20.glCompileShader(shader)
                GLES20.glAttachShader(program, shader)
            }
            GLES20.glLinkProgram(program)
            val ok = IntArray(1)
            GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, ok, 0)
            check(ok[0] == GLES20.GL_TRUE) { GLES20.glGetProgramInfoLog(program) }
            return program
        }
    }
}
