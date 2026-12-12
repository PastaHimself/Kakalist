"""One-time extension in a throwaway checkout after exact #11's apply.sh. Test sources only."""
from pathlib import Path
import hashlib

HERE = Path(__file__).resolve().parent
TEST = HERE.parents[1] / 'androidApp/src/androidTest/kotlin/com/metrolist/android/perf'
src = TEST / 'LateHomeControl.kt'
if hashlib.sha256(src.read_bytes()).hexdigest() != '020f2bd233ab5086b1fae08f413811642f9be2eaa0d4b721b3eda22fad30fc21':
    raise ValueError('Not the exact #11 fixture')
s = src.read_text()

def edit(a, b):
    global s
    if s.count(a) != 1:
        raise ValueError('Unexpected fixture context')
    s = s.replace(a, b)

edit('        var activity: Activity? = null', '''        check(mode == "late" && size == 96)
        val arm = args.getString("sampler")
        check(arm == "on" || arm == "off")
        val sampler = HomeSampler(app, arm == "on")
        var activity: Activity? = null''')
edit('                    released = System.nanoTime()', '''                    sampler.arm()
                    released = System.nanoTime()''')
edit('                    // Sample after entry transitions', '''                    sampler.finish(origin + shelf)
                    // Sample after entry transitions''')
edit('            val packed = Base64', '''            val counters = sampler.counters(released, origin + ui { capture.populated() }, origin, report)
            val packed = Base64''')
edit('digest, packed).joinToString("|")','digest, packed, counters).joinToString("|")')
edit('''                ui { activity?.finish() }''','''                try { sampler.close() } finally { ui { activity?.finish() } }''')
for kt in ('ArtStacks.kt', 'HomeSampler.kt'):
    dest = TEST / kt
    if dest.exists():
        raise ValueError('Not a clean test fixture')
    dest.write_bytes((HERE / kt).read_bytes())
src.write_text(s)
