"""Allowlisted launch/semantic evidence on this disposable benchmark, never free-form UI or logs."""
import re
import time
import subprocess
from xml.etree.ElementTree import ParseError
from benchmark_android_library import bounds, tree, nodes
from verify import PKG

FIXTURE = "com.metrolist.android.perf.HomeFixtureActivity"
MAIN = "com.metrolist.android.MainActivity"
CRASH = "com.metrolist.android.ui.screens.CrashActivity"
BUTTON = "Prepare 96 synthetic Home tracks in the isolated benchmark app"
ART = "Prepare 96 local covers and mixed Home shelves"


def activity(raw):
    names=set(re.findall(re.escape(PKG)+r"/([\w.$]+)",raw))
    if not names: return "unknown"
    if len(names)!=1:return "ambiguous"
    return {FIXTURE:"fixture",MAIN:"main",CRASH:"crash"}.get(names.pop(),"other")


def flags(ns):
    def exact(n,label):
        return any(n.get(k,"").casefold()==label.casefold() for k in ("text","content-desc"))
    btns=[n for n in ns if n.get("class")=="android.widget.Button" and n.get("clickable")=="true" and n.get("enabled")=="true"]
    found=[n for n in btns if exact(n,BUTTON)]
    return dict(prepare=len(found), artwork=sum(exact(n,ART) for n in btns),
                exact_case=any(n.get("text")==BUTTON for n in found),
                crash_title=any(exact(n,"App crashed") for n in ns),
                crash_copy=any(exact(n,"Copy logs") for n in ns),
                ready=any(n.get("text","").startswith("Ready.") for n in ns),
                home=any(exact(n,"Spotlight") for n in ns)),found


def entry(shell):
    # Explicit -S does NOT clear or change private app data.
    raw=shell("am","start","-S","-W","-n",PKG+"/"+FIXTURE)
    ok=bool(re.search(r"^Status:\s*ok\s*$",raw,re.M))
    resolved=activity("\n".join(l for l in raw.splitlines() if l.startswith("Activity:")))
    print("FIXTURE_ENTRY launch_ok=",ok,"reported=",resolved,flush=True)
    if not ok: raise ValueError("fixture explicit launch did not report success")
    # Only first, changed, and final allowlisted status; never print window titles, text,
    # package list, accessibility XML, stack traces or the launch output itself.
    last=None
    for attempt in range(6):
        window=activity(shell("dumpsys window | grep -m1 'mCurrentFocus=' || true"))
        resumed=activity(shell("dumpsys activity activities | grep -m1 'topResumedActivity=' || true"))
        try:
            state,buttons=flags(nodes(tree(shell),PKG))
        except (ValueError,ParseError,subprocess.CalledProcessError,subprocess.TimeoutExpired):
            state,buttons={"unreadable":True},[]
        now=(window,resumed,state)
        if now!=last or attempt==5:
            print("FIXTURE_ENTRY sample=",attempt+1,"window=",window,"resumed=",resumed,"flags=",state,flush=True)
            last=now
        if window=="fixture" and resumed not in ("crash","main","other","ambiguous") and len(buttons)==1 and state["artwork"]==1:
            x,y,xx,yy=bounds(buttons[0]); shell("input","tap",str((x+xx)//2),str((y+yy)//2))
            return
        if window=="crash" or resumed=="crash" or (state.get("crash_title") and state.get("crash_copy")):
            # Convert only a tightly allowlisted error taxonomy to booleans ON the emulator.
            # No log message or stack is copied to the host or published.
            bits={}
            for name,pattern in (("class_missing","ClassNotFoundException|NoClassDefFoundError"),("security_exception","SecurityException"),("fixture_named","HomeFixtureActivity"),("resources_missing","Resources.NotFoundException")):
                bits[name]=shell("if logcat -b crash -d -t 90 | grep -Eq '"+pattern+"'; then echo yes; else echo no; fi").strip()=="yes"
            print("FIXTURE_ENTRY crash_hints=",bits,flush=True);break
        time.sleep(.5)
    raise ValueError("fixture not uniquely identified in its foreground window; no coordinate guess or fallback")
