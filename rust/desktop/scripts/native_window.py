"""Cross-platform real native window gate. Read back the app's own drawn framebuffer only, not the desktop."""
import os,re,subprocess,sys,tempfile
from pathlib import Path
with tempfile.TemporaryDirectory(prefix="kakalist-frame-") as tmp:
    p=Path(tmp).resolve()/"empty";p.mkdir(mode=0o700)
    result=subprocess.run([str(Path(sys.argv[1]).resolve()),"--check-window",str(p)],capture_output=True,text=True,timeout=75)
    print(result.stdout,flush=True)
    assert result.returncode==0 and re.search(r"^KAKALIST_NATIVE_WINDOW \d+ \d+ \d+$",result.stdout,re.M),(result.returncode,result.stderr[-2000:])
    assert not list(p.iterdir()),"window-only check changed the empty profile"
