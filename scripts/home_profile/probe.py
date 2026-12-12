"""One package, two strict dex-metadata profiles; only the fork's fresh, offline API 35 runner."""
from hashlib import sha256
import json
import os
from pathlib import Path
import traceback
import re
import socket
import struct
import subprocess
import sys
import time
from xml.etree import ElementTree as ET
import zipfile
import zlib

BASE = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(BASE), str(BASE / 'phone_perf')]
from benchmark_android_library import bounds, tree, nodes
from entrypoint import FIXTURE, MAIN, BUTTON, ART, activity, flags
from editorial_view import frame
from home_ab.nofling import anchor, matching, process_id
from offline import wait_offline
from profile_android_interaction import field, frame_summary
from signer import attest
from verify import PKG, NS, verify

BRANCH = 'probe/home-profile-e157216'
SOURCE = 'e15721635bbbb48e6d8a616547398d8f01238a8a'
RECEIVER = 'androidx.profileinstaller.ProfileInstallReceiver'
READY = 'Ready. Close setup and open Kakalist Benchmark to profile the real Home.'
CASES = ('metadata', 'mixed-art')
ORDER = [(k, mode) for k, seq in zip(CASES, ['ABBA', 'BAAB']) for mode in seq]
STATUS = ('x86_64', 'speed-profile', 'install-dm')


def need(ok):
    if not ok:
        raise ValueError('incomplete or mismatched isolated Home evidence')


def fingerprint(b):
    return sha256(b).hexdigest()


def binary_profile(z, file, magic, count_size):
    name = 'assets/dexopt/baseline.' + file
    data = z.read(name)
    need(z.getinfo(name).compress_type == zipfile.ZIP_STORED and data.startswith(magic))
    n, size, packed = struct.unpack_from('<' + count_size + 'II', data, 8)
    payload = data[8 + struct.calcsize('<' + count_size + 'II'):]
    need(0 < n <= 255 and 0 < size <= 32*1024*1024 and len(payload) == packed)
    d = zlib.decompressobj()
    raw = d.decompress(payload, size + 1)
    need(d.eof and len(raw) == size and not d.unused_data)
    return n, raw, fingerprint(data)


def profiles(apk):
    """Profgen 010/P headers bind each profile to the APK's actual DEX CRC and method count."""
    with zipfile.ZipFile(apk) as z:
        need(len(z.namelist()) == len(set(z.namelist())))
        n, raw, prof = binary_profile(z, 'prof', b'pro\x00010\x00', 'B')
        m, meta, profm = binary_profile(z, 'profm', b'prm\x00002\x00', 'H')
        need(n == m)
        start = total = 0
        seen = set()
        for _ in range(n):
            keylen, classes, hot, crc, methods = struct.unpack_from('<HHIII', raw, start)
            start += 16
            key = raw[start:start+keylen].decode()
            name = 'classes.dex' if key.endswith('.apk') else re.split('[:!]', key)[-1]
            need(re.fullmatch(r'classes(?:[2-9]|[1-9]\d+)?\.dex', name) and name not in seen)
            seen.add(name)
            with z.open(name) as f:
                header = f.read(112)
            need(header.startswith(b'dex\n') and z.getinfo(name).CRC == crc and
                 struct.unpack_from('<I', header, 88)[0] == methods)
            start += keylen
            total += hot + 2*classes + (methods*2 + 7)//8
        need(start + total == len(raw) and total > 0 and meta)
        return dict(prof=prof, profm=profm, profiled_dex=n,
                    manifest=fingerprint(z.read('AndroidManifest.xml')))


def check_manifest(xml):
    verify(xml)
    receivers = [r for r in ET.fromstring(xml).findall('application/receiver')
                 if r.get(NS+'name') == RECEIVER]
    need(len(receivers) == 1 and receivers[0].get(NS+'exported') == 'true' and
         receivers[0].get(NS+'enabled','true') == 'true' and
         receivers[0].get(NS+'permission') == 'android.permission.DUMP')


def art(text, apk):
    # Reject anything but one status for the only base APK and supported ABI.
    paths = re.findall(r'(?m)^\s*path:\s*(\S+)\s*$', text)
    rows = re.findall(r'(?m)^\s*(\S+):\s*\[status=([^]]+)\]\s*\[reason=([^]]+)\]', text)
    need(paths == [apk] and text.count('[status=') == 1 and
         rows == [STATUS])
    return rows[0]


def selection(ns, window, resumed, case=None):
    need(window == resumed == 'fixture' and ns and all(n.get('package') == PKG for n in ns))
    state, _ = flags(ns)
    need(not state['crash_title'] and not state['crash_copy'])
    buttons = [n for n in ns if n.get('class') == 'android.widget.Button'
               and n.get('clickable') == n.get('enabled') == 'true'
               and n.get('visible-to-user') != 'false']
    if case is None:
        need(not buttons and sum(n.get('text') == READY and n.get('visible-to-user') != 'false'
                                 for n in ns) == 1)
        return True
    need(len(buttons) == 2 and state['prepare'] == state['artwork'] == 1 and not state['ready'])
    rect = []
    for label in (BUTTON, ART):
        matches = [n for n in buttons if n.get('text', '').casefold() == label.casefold()]
        need(len(matches) == 1)
        rect.append(bounds(matches[0]))
    need(rect[0][3] <= rect[1][1] or rect[1][3] <= rect[0][1])
    return rect[CASES.index(case)], case


def endpoint(ns, window, resumed):
    need(window == resumed == 'main' and ns and all(n.get('package') == PKG for n in ns))
    labels = {n.get(k) for n in ns if n.get('visible-to-user') != 'false'
              for k in ('text', 'content-desc')}
    need({'Kakalist', 'Home', 'Bench chip 0, chip'} <= labels)
    rect, marks = anchor(ns) or (None, ())
    need(len(marks) >= 2 and frame(ns) == (rect, list(range(1, len(marks)+1))))
    need([m[0] for m in marks] == list(range(1, len(marks)+1)))
    need(all(a[1] < a[2] <= b[1] < b[2] for a, b in zip(marks, marks[1:])))
    return rect, marks


def check_pair(rows, sha, hashes):
    need([(r['case'], r['arm']) for r in rows] == ORDER)
    for r in rows:
        need(r['dm'] == hashes[r['arm']])
        need(r['sha'] == sha and r['case'] == r['chosen'] and
             r['before'] == r['after'] == STATUS and
             r['pid'] == r['end_pid'] and r['pid'] > 0 and
             0 < r['am_ms'] <= r['observed_upper_ms'] <= 30000 and
             r['frames']['total_frames'] > 0)
        first = next(x['top'] for x in rows if x['case'] == r['case'])
        need(first[0] == r['top'][0] == r['settled'][0])
        need(matching(first[1], r['top'][1]) and matching(first[1], r['settled'][1])
             and matching(r['top'][1], r['settled'][1]))


def adb(*args, timeout=60):
    return subprocess.run(['adb', '-s', 'emulator-5554', *args], check=True,
                          capture_output=True, text=True, timeout=timeout).stdout


def shell(*args):
    return adb('shell', *args)


def observe(fn, *args):
    for _ in range(7):
        try:
            window = activity(shell("dumpsys window | grep -m1 'mCurrentFocus=' || true"))
            resumed = activity(shell("dumpsys activity activities | grep -m1 'topResumedActivity=' || true"))
            return fn(nodes(tree(shell), PKG), window, resumed, *args)
        except (ValueError, ET.ParseError, subprocess.SubprocessError):
            continue
    raise ValueError('foreground fixture not verified')


def installed(sha, digest):
    path = shell('pm', 'path', PKG).strip()
    need(re.fullmatch(r'package:/data/app/[a-zA-Z0-9_=/+.~-]+/base\.apk', path))
    apk = path[len('package:'):]
    need(shell('sha256sum', apk).split() == [sha, apk])
    dm = apk.removesuffix('apk') + 'dm'
    need(shell('sha256sum', dm).split() == [digest, dm])
    return apk


def stop():
    shell('am', 'force-stop', PKG)
    need(not shell('pidof ' + PKG + ' || true').strip())


def activity_frames(gfx, pid):
    """Fixed framework data, not a physical display or exact Home composition timer."""
    header = '** Graphics info for pid ' + str(pid) + ' [' + PKG + '] **'
    need(header in gfx)
    result = frame_summary(gfx, PKG)
    lines = gfx.split(header,1)[1].split('** Graphics info for pid',1)[0].split('---PROFILEDATA---')
    need(len(lines) == 3 and 'MainActivity' in lines[0])
    rows = lines[1].strip().splitlines()
    cols = rows[0].split(',')
    vsync, end = [cols.index(name) for name in ('IntendedVsync','FrameCompleted')]
    durations = []
    for line in rows[1:]:
        data = line.strip().split(',')
        a, b = int(data[vsync]), int(data[end])
        need(0 < a < b and b-a < 30_000_000_000)
        durations.append((b-a)/1_000_000)
    need(durations and len(durations) < 120)
    return dict(result, captured=len(durations), peak_recorded_ms=round(max(durations),2))


def verify_pair(p, sha):
    receipt = json.loads((p/'pair.json').read_text())
    hashes, counts = receipt['dm'], receipt['rows']
    need(receipt['apk'] == sha and set(hashes) == set(counts) == {'A','B'} and
         hashes['A'] != hashes['B'] and 0 < counts['A'] == counts['B']-5)
    for arm in 'AB':
        need(fingerprint((p/arm/'base.dm').read_bytes()) == hashes[arm])
    return hashes


def install(apk, dm, sha, digest):
    need(fingerprint(apk.read_bytes()) == sha and fingerprint(dm.read_bytes()) == digest)
    need(not shell('pm', 'list', 'packages', PKG).strip())
    need(adb('install-multiple', str(apk), str(dm), timeout=120).strip().endswith('Success'))
    base = installed(sha, digest)
    art(shell('pm', 'art', 'dump', PKG), base)
    return base


def trial(case, arm, base, sha, digest):
    print('CONTROL_STAGE fixture', flush=True)
    launch = shell('am', 'start', '-W', '-n', PKG+'/'+FIXTURE)
    need(re.search(r'^Status:\s*ok\s*$', launch, re.M))
    (x, y, xx, yy), chosen = observe(selection, case)
    shell('input', 'tap', str((x+xx)//2), str((y+yy)//2))
    need(observe(selection))
    stop()

    # No compile override, no reset, and no broadcast. Preserve the install-time profile.
    need(installed(sha, digest) == base)
    before = art(shell('pm', 'art', 'dump', PKG), base)
    need(not shell('pidof ' + PKG + ' || true').strip())
    print('CONTROL_STAGE home', flush=True)
    start = time.monotonic_ns()
    report = shell('am', 'start', '-W', '-n', PKG+'/'+MAIN, '-a',
                   'android.intent.action.MAIN', '-c', 'android.intent.category.LAUNCHER')
    need(re.search(r'^Status:\s*ok\s*$', report, re.M) and
         re.search(r'^LaunchState:\s*COLD\s*$', report, re.M))
    pid = int(process_id(shell, PKG))
    top = observe(endpoint)
    observed = (time.monotonic_ns()-start+999999)//1000000
    settled = observe(endpoint)
    gfx = shell('dumpsys', 'gfxinfo', PKG, 'framestats')
    frames = activity_frames(gfx, pid)
    end_pid = int(process_id(shell, PKG))
    after = art(shell('pm', 'art', 'dump', PKG), base)
    need(installed(sha, digest) == base)
    return dict(case=case, arm=arm, sha=sha, dm=digest, chosen=chosen, pid=pid, end_pid=end_pid,
                before=before, after=after, am_ms=field(report,'TotalTime'),
                observed_upper_ms=observed, top=top, settled=settled, frames=frames)


def run():
    env = dict(GITHUB_ACTIONS='true', GITHUB_EVENT_NAME='pull_request',
               GITHUB_REPOSITORY='PastaHimself/Kakalist', GITHUB_HEAD_REF=BRANCH,
               GITHUB_BASE_REF='main', HOME_PROFILE_PROBE=SOURCE)
    need(all(os.getenv(k) == v for k, v in env.items()) and os.getuid() != 0)
    need({name for _, name in socket.if_nameindex()} == {'lo'})
    need(shell('getprop','ro.build.version.sdk').strip() == '35' and
         shell('getprop','ro.product.cpu.abi').strip() == 'x86_64' and
         any(shell('getprop',k).strip() == '1' for k in ('ro.boot.qemu', 'ro.kernel.qemu')))
    p = Path(os.environ['RUNNER_TEMP'])
    apk = p / 'base.apk'
    sha = fingerprint(apk.read_bytes())
    proof = profiles(apk)
    check_manifest((p/'manifest.xml').read_text())
    cert = fingerprint((p/'runner-debug-cert.der').read_bytes())
    attest((p/'signers').read_text(), cert)
    need(sha == (p/'apk.sha').read_text().strip())
    print('CONTROL_INPUT', json.dumps(dict(source=SOURCE, apk=sha, signer=cert, **proof)), flush=True)
    hashes = verify_pair(p, sha)
    rows = []
    for case, arm in ORDER:
        print('CONTROL_STAGE install', case, arm, flush=True)
        digest = hashes[arm]
        wait_offline(shell)
        base = install(apk, p/arm/'base.dm', sha, digest)
        rows.append(trial(case, arm, base, sha, digest))
        # Never clear or replace pre-existing packages; only remove our own verified synthetic install.
        stop()
        need(installed(sha, digest) == base and adb('uninstall', PKG).strip() == 'Success')
    check_pair(rows, sha, hashes)
    keys = ('case', 'arm', 'am_ms', 'observed_upper_ms', 'frames')
    print('CONTROL_MATCHED', json.dumps([{k:r[k] for k in keys} for r in rows]), flush=True)


if __name__ == '__main__':
    try:
        run()
    except Exception as error:
        print('CONTROL_INCONCLUSIVE', type(error).__name__, 'line', traceback.extract_tb(error.__traceback__)[-1].lineno)
        sys.exit(1)
