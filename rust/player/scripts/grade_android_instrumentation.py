"""Accept only the exact, complete installed Kakalist test execution. Never infer a pass from its footer alone."""
import re
import sys
from pathlib import Path

P="com.metrolist.android."
CASES={
    (P+"playlistimport.RustPlaylistAndroidTest","bundledLibraryReadsContentResolverInputButDoesNotRelaxAndroidPolicy"),
    (P+"playback.RustExoQueueAndroidTest","realExoQueuePreservesPlayingOccurrenceWithoutStartingAudio"),
    (P+"playback.RustLocalMediaSessionAndroidTest","serviceControllerCanPauseSeekAndResumeGeneratedFileAfterNativeQueueEdit"),
}
SINGLE={next(c for c in CASES if c[0].endswith("RustLocalMediaSessionAndroidTest"))}

def grade(text,count):
    expected={1:SINGLE,3:CASES}[count]
    completed=set(); started=set(); event={}; active=None; statuses=[];ok=0
    lines=[s.strip() for s in text.splitlines() if s.strip()]
    if not lines or lines[-1]!="INSTRUMENTATION_CODE: -1":raise ValueError("missing terminal runner success")
    for line in lines:
        if any(x in line for x in ("FAILURES!!!","INSTRUMENTATION_FAILED","shortMsg=","INSTRUMENTATION_ABORTED","INSTRUMENTATION_STATUS: stack=")):raise ValueError("instrumentation reported failure")
        if line.startswith("INSTRUMENTATION_CODE:"):statuses.append(line)
        if line.startswith("OK ("):
            if line!=f"OK ({count} test{'' if count==1 else 's'})":raise ValueError("incorrect JUnit execution count")
            ok+=1
        m=re.fullmatch(r"INSTRUMENTATION_STATUS: (class|test|numtests|current|id)=(.+)",line)
        if m:
            k,v=m.groups()
            if k in event:raise ValueError("duplicate instrumentation field")
            event[k]=v
        if line.startswith("INSTRUMENTATION_STATUS_CODE:"):
            case=event.get("class"),event.get("test")
            if (case not in expected or event.get("numtests")!=str(count) or event.get("id")!="AndroidJUnitRunner"
                or event.get("current")!=str(len(completed)+1)):raise ValueError("unexpected or incomplete test identity")
            if line=="INSTRUMENTATION_STATUS_CODE: 1" and active is None and case not in started:
                started.add(case);active=case
            elif line=="INSTRUMENTATION_STATUS_CODE: 0" and active==case and case not in completed:
                completed.add(case);active=None
            else:raise ValueError("failed, skipped, duplicated or unpaired test event")
            event={}
    if completed!=expected or active or event or ok!=1 or statuses!=["INSTRUMENTATION_CODE: -1"]:raise ValueError("incomplete run")
if __name__=="__main__":
    path=Path(sys.argv[1]);count=int(sys.argv[2])
    if path.stat().st_size>2*1024**2:raise SystemExit("oversized instrumentation transcript")
    grade(path.read_text(encoding="utf-8"),count)
    print(f"Verified {count} distinct installed application test(s), no skipped/error events")
