"""API35 disposable single-SIM fixture only. Never print raw service dumps or network details."""
import re
import time


def classify(air, airplane_setting, wifi, mobile_setting, phone, connectivity, radio):
    air = air.strip() == "enabled" and airplane_setting.strip() == "1"
    wifi = wifi.strip()
    wifi = wifi if wifi in ("0", "1", "2", "3") else "unknown"
    # Radio power is stronger than the user's persisted preference: a stored preference
    # can survive airplane mode while the modem itself is powered down.
    safe_bool = lambda x: x if x in ("false","true") else "unknown"
    def flag(name):
        vals = [l.strip()[len(name):] for l in phone.splitlines() if l.strip().startswith(name)]
        return safe_bool(vals[0]) if len(vals)==1 else "unknown"
    cellular_pref = mobile_setting.strip()
    if cellular_pref not in ("0","1"): cellular_pref="unknown"
    p=[l.strip() for l in radio.splitlines() if l.strip()]
    slots=[l for l in p if l.startswith("Phone Id=")]
    power=[l for l in p if l.startswith("mRadioPowerState=")]
    single = slots == ["Phone Id=0"]
    radio_state={"mRadioPowerState=0":"off","mRadioPowerState=1":"on","mRadioPowerState=2":"unavailable"}.get(power[0],"unknown") if len(power)==1 else "unknown"
    net = [l.strip() for l in connectivity.splitlines() if l.strip()]
    return dict(airplane=air,wifi=wifi,single=single,radio=radio_state,
                default="none" if net==["Active default network: none"] else "present-or-unknown",
                mobile_pref=cellular_pref,user_pref=flag("isUserDataEnabled="),internet_pref=flag("isDataEnabled(internet)="))


def accepted(state):
    return (state["airplane"] and state["wifi"] in ("0","3") and state["single"]
            and state["radio"]=="off" and state["default"]=="none")


def wait_offline(shell, deadline=25, sleep=time.sleep, clock=time.monotonic):
    end = clock() + deadline
    while True:
        # Project onto only the three known booleans/absence marker on the emulator;
        # do not transfer telephony registry, network IDs, or device/account metadata.
        phone = shell("timeout 4 dumpsys activity service com.android.phone/.TelephonyDebugService | grep -E '^[[:space:]]*(isUserDataEnabled=|isDataEnabled\\(internet\\)=)' || true")
        net = shell("timeout 4 dumpsys connectivity | grep -E '^[[:space:]]*Active default network:' | sed -E 's/(Active default network: )[0-9]+/\\1present/' || true")
        radio=shell("timeout 4 dumpsys telephony.registry | grep -E '^[[:space:]]*(Phone Id=|mRadioPowerState=)' || true")
        state = classify(shell("cmd","connectivity","airplane-mode"), shell("settings","get","global","airplane_mode_on"),
                         shell("settings","get","global","wifi_on"), shell("settings","get","global","mobile_data"),phone,net,radio)
        if accepted(state):
            print("OFFLINE_PREFLIGHT_OK",state,flush=True)
            return
        if clock()>=end:
            raise ValueError(f"offline preflight failed: {state}")
        sleep(.5)


if __name__=="__main__":
    import os,subprocess
    if os.environ.get("GITHUB_ACTIONS")!="true": raise SystemExit("not a hosted fixture")
    def shell(*a):
        return subprocess.check_output(["adb","-s","emulator-5554","shell",*a],text=True,timeout=12)
    if (shell("getprop","ro.boot.qemu").strip()!="1" and shell("getprop","ro.kernel.qemu").strip()!="1") or shell("getprop","ro.build.version.sdk").strip()!="35":
        raise SystemExit("not the disposable API35 emulator")
    wait_offline(shell)
