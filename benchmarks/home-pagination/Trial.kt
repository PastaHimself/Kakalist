import com.metrolist.shared.model.Chip
import com.metrolist.shared.viewmodels.HomePaginationTrigger
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import java.lang.management.ManagementFactory

private class Chips(private val values: List<Chip>) : AbstractList<Chip>() {
    var reads = 0L
    override val size get() = values.size
    override fun get(index: Int) = values[index].also { reads++ }
}
fun main(args: Array<String>) {
    val bean = ManagementFactory.getThreadMXBean() as com.sun.management.ThreadMXBean
    check(bean.isThreadAllocatedMemorySupported)
    bean.isThreadAllocatedMemoryEnabled = true
    val values = List(24) { Chip("Genre $it", "genre-$it") }
    for (round in 0 until 12) {
        for (scenario in listOf("offscreen", "edge", "known_cursor")) {
            val chips = Chips(values)
            val state = HomeUiState(chips = chips, usedHomeChips = values.take(12),
                continuation = if (scenario == "known_cursor") "fixture-cursor" else null)
            val trigger = HomePaginationTrigger()
            var requests = 0
            val beginAlloc = bean.currentThreadAllocatedBytes
            val start = System.nanoTime()
            repeat(4000) { if (trigger.shouldLoad(state, scenario != "offscreen", it.toLong())) requests++ }
            val elapsed = System.nanoTime() - start
            val bytes = bean.currentThreadAllocatedBytes - beginAlloc
            check(requests == if (scenario == "offscreen") 0 else 1)
            if (round >= 6) println("${args[0]},${args[1]},${round-5},$scenario,4000,$elapsed,$bytes,${chips.reads},$requests")
        }
    }
}
