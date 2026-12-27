package app.clampcam.link

import java.nio.ByteBuffer
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit

/** 카메라와 인코더. 여러 스레드에서 호출될 수 있음. */
interface Camera {
    /** 이미 찍고 있으면 새 설정으로 다시 시작. 결과는 [VideoSink.state]로 알림. */
    fun start(request: Command.Start, sink: VideoSink)
    fun stop()
    fun set(change: Command.Set)
    fun requestKeyframe()
    fun setBitrate(bps: Int)
}

interface VideoSink {
    fun state(state: Event.State)
    fun config(bytes: ByteArray)
    fun frame(capturedUs: Long, keyframe: Boolean, data: ByteBuffer)
}

enum class Route { USB, WIFI }

/** 화면에 보여 줄 연결. */
data class LinkInfo(val pc: String, val route: Route)

/**
 * 카메라 하나를 PC 한 대의 여러 연결이 이어받게 함.
 *
 * 케이블을 꽂거나 뽑으면 같은 PC가 다른 경로로 다시 접속함.
 * 이때 카메라를 끄지 않아야 화면이 거의 끊기지 않음.
 */
class PhoneHub(
    private val camera: Camera,
    private val listener: Listener,
    /** 연결이 끊긴 뒤 카메라를 켜 둔 채 같은 PC를 기다리는 시간. */
    private val graceMs: Long = 3000,
) {
    interface Listener {
        /** null이면 연결된 PC가 없음. */
        fun onLink(link: LinkInfo?)
        fun onState(state: Event.State)
    }

    private class Member(val session: PhoneSession, val info: LinkInfo)

    private val timer = ScheduledThreadPoolExecutor(1) { Thread(it, "clampcam-grace").apply { isDaemon = true } }
    private val members = mutableListOf<Member>()
    private var pcId: String? = null
    private var grace: ScheduledFuture<*>? = null

    /** 영상을 받는 연결. */
    @Volatile
    private var owner: PhoneSession? = null

    /** 카메라가 찍고 있거나 여는 중인 설정. */
    private var active: Command.Start? = null

    @Volatile
    private var config: ByteArray? = null
    private var last = Event.State(streaming = false, lens = "")
    private var battery: Event.Battery? = null

    // 카메라를 멈출 때 영상 스레드가 끝나기를 기다릴 수 있어, config와 frame에서는 잠그지 않음.
    private val relay = object : VideoSink {
        override fun state(state: Event.State) = synchronized(this@PhoneHub) {
            if (!state.streaming) active = null
            show(state)
        }

        override fun config(bytes: ByteArray) {
            config = bytes
            owner?.config(bytes)
        }

        override fun frame(capturedUs: Long, keyframe: Boolean, data: ByteBuffer) {
            owner?.frame(capturedUs, keyframe, data)
        }
    }

    /** 다른 PC가 연결되어 있으면 false. */
    @Synchronized
    internal fun join(session: PhoneSession, id: String, info: LinkInfo): Boolean {
        if (pcId != null && pcId != id) return false
        pcId = id
        members += Member(session, info)
        battery?.let(session::battery)
        showLink()
        return true
    }

    @Synchronized
    internal fun leave(session: PhoneSession) {
        members.removeAll { it.session === session }
        if (owner === session) {
            owner = null
            if (active != null && !timer.isShutdown) {
                grace = timer.schedule(::giveUp, graceMs, TimeUnit.MILLISECONDS)
                return
            }
        }
        if (grace == null) showLink()
    }

    @Synchronized
    private fun giveUp() {
        if (grace == null) return
        grace = null
        stopCamera()
        show(Event.State(streaming = false, lens = last.lens))
        showLink()
    }

    @Synchronized
    internal fun start(session: PhoneSession, request: Command.Start) {
        grace?.cancel(false)
        grace = null
        val before = active
        owner = session
        active = request
        showLink()
        if (before != null && before.copy(bitrate = request.bitrate) == request) {
            // 경로만 바뀜. 아직 여는 중이면 상태와 설정은 준비되는 대로 새 연결로 감.
            if (last.streaming) show(last)
            config?.let(session::config)
            camera.setBitrate(request.bitrate)
            camera.requestKeyframe()
        } else {
            config = null
            camera.start(request, relay)
        }
    }

    @Synchronized
    internal fun stop(session: PhoneSession) {
        if (owner != null && owner !== session) return
        stopCamera()
        val off = Event.State(streaming = false, lens = last.lens)
        if (owner == null) session.state(off) else show(off)
    }

    @Synchronized
    internal fun set(session: PhoneSession, change: Command.Set) {
        if (owner != null && owner !== session) return
        camera.set(change)
        last = last.copy(
            zoom = change.zoom ?: last.zoom,
            ev = change.ev ?: last.ev,
            focusLock = change.focusLock ?: last.focusLock,
            wbLock = change.wbLock ?: last.wbLock,
            torch = change.torch ?: last.torch,
        )
        listener.onState(last)
    }

    internal fun requestKeyframe(session: PhoneSession) {
        if (owner === session) camera.requestKeyframe()
    }

    internal fun setBitrate(session: PhoneSession, bps: Int) {
        if (owner === session) camera.setBitrate(bps)
    }

    /** 폰 화면에서 송출을 멈춤. */
    @Synchronized
    fun stopFromPhone() {
        if (active == null) return
        stopCamera()
        show(Event.State(streaming = false, lens = last.lens, reason = StopReason.STOPPED_ON_PHONE))
        grace?.let {
            it.cancel(false)
            grace = null
            showLink()
        }
    }

    /** 폰 화면에서 렌즈를 바꿈. */
    @Synchronized
    fun switchLens(lens: Lens) {
        val session = owner ?: return
        // 렌즈가 못 내는 fps는 카메라가 낮춤. 여기서 낮추면 원래 렌즈로 돌아와도 낮은 채로 남음.
        active?.let { session.start(it.copy(lens = lens.id)) }
    }

    /** 폰 화면에서 배율을 바꿈. */
    @Synchronized
    fun setZoomFromPhone(zoom: Float) {
        camera.set(Command.Set(zoom = zoom))
        show(last.copy(zoom = zoom))
    }

    /** 폰의 배터리 상태를 연결된 PC에 알림. 같은 값은 다시 보내지 않음. */
    @Synchronized
    fun setBattery(now: Event.Battery) {
        if (now == battery) return
        battery = now
        members.forEach { it.session.battery(now) }
    }

    /** 등록을 해제한 PC의 연결을 모두 끊음. */
    fun disconnect(id: String) {
        val sessions = synchronized(this) { if (pcId == id) members.map { it.session } else emptyList() }
        sessions.forEach { it.disconnect() }
    }

    /** 모든 연결을 끊고 더 기다리지 않음. */
    fun close() {
        val sessions = synchronized(this) {
            timer.shutdownNow()
            members.map { it.session }
        }
        sessions.forEach { it.disconnect() }
    }

    private fun stopCamera() {
        active = null
        camera.stop()
    }

    private fun show(state: Event.State) {
        last = state
        owner?.state(state)
        listener.onState(state)
    }

    private fun showLink() {
        if (members.isEmpty()) {
            pcId = null
            owner = null
        }
        listener.onLink((members.find { it.session === owner } ?: members.lastOrNull())?.info)
    }
}
