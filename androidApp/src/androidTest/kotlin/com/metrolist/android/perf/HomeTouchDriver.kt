package com.metrolist.android.perf

import android.os.Build
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.view.InputDevice
import android.view.InputEvent
import android.view.MotionEvent

/** Shell-only input driver from the installed test APK: never runs in the measured app's process. */
object HomeTouchDriver {
    @JvmStatic fun main(args: Array<String>) {
        check(Process.myUid() == 2000 && Build.VERSION.SDK_INT == 35 && Build.HARDWARE in listOf("ranchu","goldfish"))
        require(args.size == 5)
        val (x, from, to, strokes) = args.take(4).map { it.toInt() }
        val fast = when (args[4]) { "fling" -> true; "hold" -> false; else -> error("mode") }
        require(x >= 0 && from >= 0 && to >= 0 && from != to && strokes in 1..3)
        if (Looper.myLooper() == null) Looper.prepareMainLooper()
        val manager = Class.forName("android.hardware.input.InputManagerGlobal").getMethod("getInstance").invoke(null)
        val inject = manager.javaClass.getMethod("injectInputEvent", InputEvent::class.java, Int::class.javaPrimitiveType)
        var maxLate = 0L
        repeat(strokes) {
            val down = SystemClock.uptimeMillis()
            fun event(action: Int, y: Float, target: Long) {
                val deadline = down + target
                SystemClock.sleep((deadline - SystemClock.uptimeMillis()).coerceAtLeast(0))
                val now = SystemClock.uptimeMillis()
                maxLate = maxOf(maxLate, now-deadline)
                val e = MotionEvent.obtain(down,now,action,x.toFloat(),y,0)
                e.source = InputDevice.SOURCE_TOUCHSCREEN
                try { check(inject.invoke(manager,e,0) == true) { "Android rejected input" } }
                finally { e.recycle() }
            }
            event(MotionEvent.ACTION_DOWN, from.toFloat(),0)
            val tick = if (fast) 5L else 20L
            for (i in 1..24) event(MotionEvent.ACTION_MOVE,from+(to-from)*i/24f,i*tick)
            if (!fast) for (i in 1..12) event(MotionEvent.ACTION_MOVE,to.toFloat(),480+i*20L)
            event(MotionEvent.ACTION_UP,to.toFloat(),if (fast) 122 else 721)
            SystemClock.sleep(350)
        }
        check(maxLate <= 60) { "Input timing exceeded 60 ms allowance: $maxLate" }
        println("HOME_TOUCH_OK strokes=$strokes max_late_ms=$maxLate")
    }
}
