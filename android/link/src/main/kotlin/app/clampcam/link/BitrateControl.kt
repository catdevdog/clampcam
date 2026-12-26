package app.clampcam.link

/** 전송이 밀리면 비트레이트를 낮추고, 안정되면 요청값까지 다시 올림. */
class BitrateControl(private val target: Int) {
    var current = target
        private set
    private var lastDrop = Long.MIN_VALUE
    private var lastChange = Long.MIN_VALUE

    /** 바꿔야 할 값. 그대로면 null. */
    @Synchronized
    fun onOverflow(nowUs: Long): Int? {
        val recent = lastDrop != Long.MIN_VALUE && nowUs - lastDrop < DROP_INTERVAL_US
        if (recent) return null
        lastDrop = nowUs
        return change((current / 10 * 7).coerceAtLeast(MIN), nowUs)
    }

    /** 프레임마다 호출. */
    @Synchronized
    fun onFrame(nowUs: Long): Int? {
        if (current >= target || nowUs - maxOf(lastDrop, lastChange) < RAISE_AFTER_US) return null
        return change(current / 100 * 115, nowUs)
    }

    private fun change(value: Int, nowUs: Long): Int? {
        val next = value.coerceAtMost(target)
        if (next == current) return null
        current = next
        lastChange = nowUs
        return next
    }

    private companion object {
        const val MIN = 1_000_000
        const val DROP_INTERVAL_US = 1_000_000L
        const val RAISE_AFTER_US = 10_000_000L
    }
}
