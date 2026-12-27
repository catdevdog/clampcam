package app.clampcam.link

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

@OptIn(ExperimentalSerializationApi::class)
val LinkJson = Json {
    classDiscriminator = "t"
    encodeDefaults = true
    explicitNulls = false
    ignoreUnknownKeys = true
}

@Serializable
data class PcHello(
    val protocol: Int,
    val role: String,
    val name: String,
    val app: String,
    /** 인증서의 지문. 경로가 바뀌어도 같은 PC인지 알아보는 데 씀. */
    val id: String? = null,
    /** 등록만 하고 끊음. */
    val pair: Boolean? = null,
)

@Serializable
data class PhoneHello(
    val protocol: Int = PROTOCOL_VERSION,
    val role: String = "phone",
    val name: String,
    val app: String,
    val lenses: List<Lens>,
    /** 인증서의 지문. */
    val id: String? = null,
    /** QR 코드를 본 폰이라는 증거. 등록할 때만 보냄. */
    val proof: String? = null,
)

@Serializable
data class Lens(
    val id: String,
    val facing: String,
    @SerialName("zoom_min") val zoomMin: Float,
    @SerialName("zoom_max") val zoomMax: Float,
    /** `[가로, 세로]` 목록. */
    val sizes: List<List<Int>>,
    @SerialName("max_fps") val maxFps: Int,
    val torch: Boolean,
    /** 노출 범위. 바꿀 수 없으면 둘 다 0. */
    @SerialName("ev_min") val evMin: Float = 0f,
    @SerialName("ev_max") val evMax: Float = 0f,
    @SerialName("focus_lock") val focusLock: Boolean = false,
    @SerialName("wb_lock") val wbLock: Boolean = false,
)

/** PC → 폰 */
@Serializable
sealed interface Command {
    @Serializable
    @SerialName("start")
    data class Start(val lens: String, val width: Int, val height: Int, val fps: Int, val bitrate: Int) : Command

    @Serializable
    @SerialName("stop")
    data object Stop : Command

    @Serializable
    @SerialName("set")
    data class Set(
        val zoom: Float? = null,
        val ev: Float? = null,
        @SerialName("focus_lock") val focusLock: Boolean? = null,
        @SerialName("wb_lock") val wbLock: Boolean? = null,
        val torch: Boolean? = null,
    ) : Command

    @Serializable
    @SerialName("keyframe")
    data object Keyframe : Command
}

/** 폰 → PC */
@Serializable
sealed interface Event {
    @Serializable
    @SerialName("state")
    data class State(
        val streaming: Boolean,
        val lens: String,
        val width: Int = 0,
        val height: Int = 0,
        val fps: Int = 0,
        val zoom: Float = 1f,
        val ev: Float = 0f,
        @SerialName("focus_lock") val focusLock: Boolean = false,
        @SerialName("wb_lock") val wbLock: Boolean = false,
        val torch: Boolean = false,
        val reason: String? = null,
    ) : Event

    @Serializable
    @SerialName("battery")
    data class Battery(
        /** 0~100. */
        val level: Int,
        /** 다 충전되어 꽂혀 있을 때도 true. */
        val charging: Boolean,
    ) : Event
}

object StopReason {
    const val CAMERA_IN_USE = "camera_in_use"
    const val CAMERA_ERROR = "camera_error"
    const val PERMISSION = "permission"
    const val STOPPED_ON_PHONE = "stopped_on_phone"
}

@Serializable
data class ErrorMessage(val code: String, val message: String)
