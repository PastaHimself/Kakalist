"""One-device ABBA gate. Reject different render paths or content, not slowness."""
import json, sys, statistics
from pathlib import Path

def grade(blocks):
    if len(blocks)!=4: raise ValueError("need A1 B1 B2 A2")
    for field in ("sdk","abi","resolution","density"):
        if len({b[field] for b in blocks})!=1: raise ValueError("different devices: "+field)
    if blocks[0]["sdk"]!=35: raise ValueError("requires API 35")
    for b in blocks:
        if len(b["samples"])!=3: raise ValueError("incomplete block")
    out={}
    for metric in ("first_scroll","repeat_scroll"):
        deltas=[]
        for a,b in [(blocks[0],blocks[1]),(blocks[3],blocks[2])]:
            for x,y in zip(a["samples"],b["samples"]):
                if x["start_rows"]!=y["start_rows"] or any(abs(x[metric][k]-y[metric][k])>2 for k in ("first","last")):
                    raise ValueError("unmatched traversal for "+metric)
            med=lambda z:statistics.median(s[metric]["p95_ms"] for s in z["samples"])
            deltas.append(med(b)-med(a))
        out[metric]={"B_minus_A_block_median_p95_ms":deltas}
    return out

if __name__=="__main__":
    print(json.dumps(grade([json.loads(Path(p).read_text()) for p in sys.argv[1:]])))
