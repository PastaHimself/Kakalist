#!/usr/bin/env bash
set -euo pipefail
sim=${1:?disposable simulator uuid}; id=${2:?installed original app id}
data=$(xcrun simctl get_app_container "$sim" "$id" data)
# Never inspect a non-simulator container; no destructive cleanup of a real library or user's device.
[[ "$data" == */CoreSimulator/Devices/"$sim"/data/Containers/Data/Application/* ]]
docs="$data/Documents"
for phase in save restore browse interrupt; do
  [[ ! -e "$docs/rust-offline-$phase.ok" && ! -e "$docs/rust-offline-$phase.failed" && ! -e "$docs/rust-offline-$phase.stage" ]]
  xcrun simctl launch "$sim" "$id" "--kakalist-offline-proof=$phase" -iosOnboardingComplete YES
  for _ in {1..180}; do
    [[ ! -f "$docs/rust-offline-$phase.failed" ]] || { cat "$docs/rust-offline-$phase.failed"; exit 1; }
    [[ ! -f "$docs/rust-offline-$phase.ok" ]] || break
    sleep 1
  done
  if [[ ! -s "$docs/rust-offline-$phase.ok" ]]; then
    stage=not-entered
    if [[ -f "$docs/rust-offline-$phase.stage" ]]; then
      read -r stage <"$docs/rust-offline-$phase.stage" || :
      case "$stage" in app-init|view-task|controller-ready|wave-written|private-copy|start-returned|play-progressed) ;; *) stage=unknown;; esac
    fi
    echo "Missing required $phase result; last confirmed app stage=$stage" >&2
    exit 1
  fi
  python3 - "$phase" "$docs" "$data/Library/Application Support/kakalist-offline-v1" <<'PY'
import hashlib,pathlib,sys,time
phase,docs,root=sys.argv[1:];root=pathlib.Path(root)
tag,idx,position,paused=(pathlib.Path(docs)/f"rust-offline-{phase}.ok").read_text().split()
assert tag==phase
if phase=="interrupt": assert idx=="1" and paused=="true" and int(position)>800
elif phase=="browse": assert idx=="1" and paused=="false" and int(position)>750
else: assert idx=="2" and (paused=="true" and abs(int(position)-3000)<=100 if phase=="save" else paused=="false" and int(position)>3600)
if phase=="save":
    for _ in range(20):
        b=(root/"player-session-v1").read_bytes()
        if len(b)==161 and b[:8]==b"KKSESS01" and hashlib.sha256(b[:129]).digest()==b[129:] and int.from_bytes(b[104:108],"big")==3 and int.from_bytes(b[108:112],"big")==2 and abs(int.from_bytes(b[112:120],"big")-3000)<=100 and b[128]==1: break
        time.sleep(.25)
    else: raise AssertionError("confirmed pause was never durably saved")
print(phase,"occurrence",idx,"position",position,"paused",paused)
PY
  xcrun simctl terminate "$sim" "$id"
done
