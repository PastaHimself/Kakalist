"""True UI input with synthetic provider adapter; run only inside an isolated no-route Linux network namespace."""
import importlib.util,os,socket,subprocess as sp,sys,tempfile,time
from pathlib import Path
spec=importlib.util.spec_from_file_location("xhelper",Path(__file__).resolve().parents[2]/"player/scripts/smoke_x11.py")
h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
assert {name for _,name in socket.if_nameindex()}=={"lo"} and not [ln for ln in Path("/proc/net/route").read_text().splitlines() if ln.strip() and not ln.startswith("Iface")] and "xvfb-run" in os.environ.get("XAUTHORITY",""),"requires a no-route network namespace and its own Xvfb"
with tempfile.TemporaryDirectory(prefix="discovery-ui-") as t:
    home=Path(t);env={k:v for k,v in os.environ.items() if not k.startswith("KAKALIST_")}
    env.update(HOME=str(home),XDG_DATA_HOME=str(home/"data"),XDG_CONFIG_HOME=str(home/"config"),XDG_CACHE_HOME=str(home/"cache"),LIBGL_ALWAYS_SOFTWARE="1")
    p=sp.Popen([str(Path(sys.argv[1]).resolve()),"--fixture-search"],env=env)
    try:
        w=h.until(lambda:h.call("xdotool","search","--onlyvisible","--pid",str(p.pid)).splitlines()[0]);h.call("xdotool","windowfocus","--sync",w)
        def wait(s):
            try:h.until(lambda:s in h.call("xdotool","getwindowname",w))
            except AssertionError:raise AssertionError((s,h.call("xdotool","getwindowname",w)))
        def key(*keys):h.call("xdotool","key","--clearmodifiers",*keys)
        def query(s):key("F2");time.sleep(.1);key("ctrl+a");h.call("xdotool","type","--clearmodifiers",s)
        wait("No account");key("F8");wait("Offline until");query("fixture");time.sleep(.15);wait("Offline until");key("ctrl+Return");wait("Enable anonymous")
        key("F9");wait("explicitly submit");key("ctrl+Return");wait("2 public song results; metadata only. More available.")
        key("ctrl+n");wait("3 public song results; metadata only. Repeated cursor; stopped.")
        key("Return");time.sleep(.15);wait("metadata only");assert not list((home/"data").rglob("*.kkl"))
        query("unavailable");key("ctrl+Return");wait("unsupported; no results shown")
        query("refused");key("ctrl+Return");wait("declined (429)");key("ctrl+Return");wait("rate limit")
        key("F8");wait("Offline Library");key("F8");wait("Offline until");key("ctrl+Return");wait("Enable anonymous")
        h.wm_close(w);assert p.wait(timeout=8)==0
        assert not list((home/"data").rglob("*.kkl"))
        print("No-route GUI: offline open/type/denied submit, explicit opt-in, two pages with one cross-page duplicate and cursor loop suppression, no remote play, unavailable/429/no retry, session reset. Public requests: zero.")
    finally:
        if p.poll() is None:p.terminate();p.wait(timeout=8)
