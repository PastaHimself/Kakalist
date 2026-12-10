"""API35 disposable single-SIM fixture only. Never print raw service dumps or network details."""
import re
import time


def classify(air, airplane_setting, wifi, mobile_setting, phone, connectivity):
    air = air.strip() == "enabled" and airplane_setting.strip() == "1"
    wifi = wifi.strip()
    wifi = wifi if wifi in ("0", "1", "2", "3") else "unknown"
    # Android 15 DataSettingsManager prints both user preference and effective internet data.
    # Older single-SIM images may expose only the explicit Global.MOBILE_DATA setting.
    lines = [line.strip() for line in phone.splitlines() if line.strip()]
    flags = {key: [line[len(key):] for line in lines if line.startswith(key)]
             for key in ("isUserDataEnabled=", "isDataEnabled(internet)=")}
    mobile_setting = mobile_setting.strip()
    if lines:
        mobile = "off" if (all(vals and all(v=="false" for v in vals) for vals in flags.values())
                           and all(any(line.startswith(k) for k in flags) for line in lines)
                           and mobile_setting in ("0","null","")) else "on-or-unknown"
    else:
        mobile = "off" if mobile_setting == "0" else "on-or-unknown"
    defaults = [line.strip() for line in connectivity.splitlines() if line.strip()]
    network = "none" if defaults == ["Active default network: none"] else "present-or-unknown"
    return air, wifi, mobile, network


def wait_offline(shell, deadline=25, sleep=time.sleep, clock=time.monotonic):
    end = clock() + deadline
    while True:
        # Project onto only the three known booleans/absence marker on the emulator;
        # do not transfer telephony registry, network IDs, or device/account metadata.
        phone = shell("timeout 4 dumpsys activity service com.android.phone/.TelephonyDebugService | grep -E '^[[:space:]]*(isUserDataEnabled=|isDataEnabled\\(internet\\)=)' || true")
        net = shell("timeout 4 dumpsys connectivity | grep -E '^[[:space:]]*Active default network:' | sed -E 's/(Active default network: )[0-9]+/\\1present/' || true")
        state = classify(shell("cmd","connectivity","airplane-mode"), shell("settings","get","global","airplane_mode_on"),
                         shell("settings","get","global","wifi_on"), shell("settings","get","global","mobile_data"),phone,net)
        air,wifi,mobile,network = state
        if air and wifi in ("0","3") and mobile=="off" and network=="none":
            print(f"OFFLINE_PREFLIGHT_OK airplane=enabled wifi={wifi} mobile=off active_default=none",flush=True)
            return
        if clock()>=end:
            raise ValueError(f"offline preflight failed: airplane={air} wifi={wifi} mobile={mobile} default={network}")
        sleep(.5)
