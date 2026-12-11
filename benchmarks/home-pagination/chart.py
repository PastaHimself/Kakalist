"""Generate the README chart from the committed raw CSV; Python standard library only."""
import csv, statistics as st, sys
from pathlib import Path
out = Path(sys.argv[1] if len(sys.argv)>1 else Path(__file__).parent/"results")
rows=list(csv.DictReader((out/"samples.csv").open()))
arms=["Metrolist","Kakalist"]
cases=[("offscreen","Away from end"),("edge","At edge · chip lookup"),("known_cursor","At edge · known cursor")]
def med(arm,case,field):
    selected=[r for r in rows if r["arm"]==arm and r["scenario"]==case]
    groups={p:[int(r[field]) for r in selected if r["process"]==p] for p in {r["process"] for r in selected}}
    assert len(groups)==4 and all(len(g)==6 for g in groups.values())
    assert all(int(r["calls"])==4000 and int(r["positive_decisions"])==int(case!="offscreen") for r in selected)
    return st.median(st.median(g) for g in groups.values())
values=[[med(a,k,"nanoseconds")/1e6 for a in arms] for k,_ in cases]
maxv=max(max(row) for row in values)
elements=[]
def txt(x,y,text,size=16,color="#e8edf2",weight=400):
    elements.append(f'<text x="{x}" y="{y}" font-family="system-ui,sans-serif" font-size="{size}" fill="{color}" font-weight="{weight}">{text}</text>')
txt(24,38,"Home pagination decision",26,weight=700)
txt(24,65,"Median milliseconds per 4,000 calls · lower is better",15,"#bac8cf")
colors=["#f1ae72","#70d4c0"]
for i,((_,label),row) in enumerate(zip(cases,values)):
    top=102+i*94
    txt(24,top,label,17,weight=650)
    for j,(arm,val,color) in enumerate(zip(arms,row,colors)):
        y=top+10+j*23
        txt(24,y+12,arm,13,"#dae3e9")
        w=350*val/maxv
        elements.append(f'<rect x="113" y="{y}" width="{w:.3f}" height="13" rx="3" fill="{color}"/>')
        txt(round(120+w,2),y+12,f'{val:.3f} ms',13)
txt(24,390,"One Kotlin/JVM operation on Linux. Not Android frame time or app FPS.",13,"#bac8cf")
svg='<svg xmlns="http://www.w3.org/2000/svg" width="600" height="412" viewBox="0 0 600 412" role="img" aria-labelledby="title desc"><title id="title">Metrolist and Kakalist Home pagination decision time</title><desc id="desc">Kakalist reduces time in both synthetic chip-lookup cases but takes longer in the known-cursor control. The bars use one zero-based linear scale.</desc><rect width="100%" height="100%" rx="12" fill="#19242c"/>' + ''.join(elements)+'</svg>\n'
(out/"home-pagination.svg").write_text(svg)
for (key,label),row in zip(cases,values):
    print(label, *(f'{a}: {v:.3f} ms; {med(a,key,"allocated_bytes"):,.0f} B; {med(a,key,"chip_reads"):,.0f} reads' for a,v in zip(arms,row)), sep=" | ")
