"""Synthetic disposable API35 fixture only; output never includes free-form device data."""
import re
from pathlib import Path

PKG = "com.metrolist.music.benchmark"
MAP = Path("androidApp/build/outputs/mapping/benchmark/mapping.txt")
ERRORS = {"SecurityException","IllegalStateException","RuntimeException","IllegalArgumentException",
          "ClassNotFoundException","NoClassDefFoundError","ExceptionInInitializerError","NullPointerException"}
LINE = re.compile(r'^\s*\d\d-\d\d\s+[\d:.]+\s+(\d+)\s+(\d+)\s+E\s+AndroidRuntime\s*:\s?(.*)$')
FRAME = re.compile(r'^\s*at ([\w.$]+)\.([\w$<>]+)\(')


def arm(shell):
    rows = shell("cmd","package","list","packages","-U",PKG).strip()
    match = re.fullmatch(r'package:'+re.escape(PKG)+r' uid:([1-9][0-9]{3,8})', rows)
    if not match: raise ValueError("fixture UID not unique")
    shell("logcat","-b","crash","-c")
    return match[1]


def symbols(frames, mapping):
    wanted = {c for c,m in frames}
    by_frame = {}
    owner = obf = None
    for line in mapping:
        if not line.startswith((" ", "#")):
            found = re.fullmatch(r'([\w.$]+) -> ([\w.$]+):\s*', line)
            owner,obf = found.groups() if found else (None,None)
        elif obf in wanted and line.startswith(" "):
            found = re.fullmatch(r'\s*(?:\d+:\d+:)?[^ ]+ ([\w.$<>]+)\([^)]*\)(?::\d+(?::\d+)?)? -> ([\w$<>]+)\s*',line)
            if found:
                method, short = found.groups()
                origin = method if "." in method else owner+"."+method
                by_frame.setdefault((obf,short),set()).add(origin)
    out=[]
    for f in frames:
        entries=by_frame.get(f,set())
        if len(entries)==1:
            val=next(iter(entries))
            if val.startswith(("com.metrolist.android.","com.metrolist.shared.")) and val not in out:
                out.append(val)
    return out[:3]


def security_sites(rows):
    # Only emit fixed categories. Never print an exception message, package path, or arbitrary symbol.
    sites = {
        "internet-permission": r"(?i)\binternet\b",
        "network-state": r"ACCESS_NETWORK_STATE",
        "dns": r"java\.net\.Inet\w*Address|android\.net\.DnsResolver|android_getaddrinfo",
        "socket": r"java\.net\.\w*Socket|libcore\.io\.\w+\.(?:socket|connect)|EPERM|EACCES",
        "connectivity": r"android\.net\.(?:I?ConnectivityManager|Network\b)",
        "job-scheduler": r"android\.app\.job\.|JobScheduler",
        "activity-manager": r"android\.app\.(?:I?ActivityManager|ContextImpl)",
        "component-enable": r"setComponentEnabledSetting",
        "package-manager": r"android\.(?:content\.pm\.|app\.ApplicationPackageManager)",
        "notifications": r"android\.app\.I?NotificationManager",
        "foreground-service": r"FOREGROUND_SERVICE|startForeground",
        "webview": r"android\.webkit\.",
        "receiver": r"RECEIVER_(?:NOT_)?EXPORTED|registerReceiver",
        "account": r"android\.accounts\.",
    }
    return [label for label,pattern in sites.items() if any(re.search(pattern,row) for row in rows)]


def classify(raw,mapping):
    groups={}
    for line in raw.splitlines():
        m=LINE.fullmatch(line)
        if not m: continue
        pid,tid,msg=m.groups()
        records=groups.setdefault((pid,tid),[])
        if msg.startswith("FATAL EXCEPTION:"):
            records.append([])
        elif records: records[-1].append(msg)
    events=[rows for (pid,_),records in groups.items() for rows in records
            if rows and rows[0]=="Process: "+PKG+", PID: "+pid]
    if len(events)!=1: return {"main_fatal":"absent_or_ambiguous"}
    categories=[]; frames=[]
    for row in events[0]:
        ex=re.match(r'^(?:Caused by: )?(?:[\w$]+\.)+([\w$]+)(?::|$)',row)
        if ex and ex[1] in ERRORS: categories.append(ex[1])
        frame=FRAME.match(row)
        if frame: frames.append(frame.groups())
    result=dict(main_fatal="confirmed",categories=categories[:6],mapped_frames=symbols(frames,mapping))
    if "SecurityException" in categories:
        sites=security_sites(events[0])
        if sites: result["security_indicators"]=sites
    return result


def report(shell,uid):
    if not re.fullmatch(r'[1-9][0-9]{3,8}', uid): raise ValueError("invalid test UID")
    raw=shell("logcat","-b","crash","-d","--uid="+uid,"-v","threadtime","AndroidRuntime:E","'*:S'")
    with MAP.open(encoding="utf-8") as mapping:
        print("SCOPED_FIXTURE_CRASH", classify(raw,mapping), flush=True)
