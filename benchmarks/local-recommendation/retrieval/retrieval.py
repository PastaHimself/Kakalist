"""RE1: independent bounded retrieval only; stdout is aggregate data, not a listen log."""
import argparse,collections,hashlib,json,sys
import numpy as np
from pathlib import Path
C=collections.Counter
def unique(v): return list(dict.fromkeys(v))
def interleave(rows):
 for j in range(max((len(x) for x in rows),default=0)):
  for x in rows:
   if len(x)>j:yield x[j]
def prepare(train,arts):
 pop=C(i for t,u,i in train);head=sorted(pop,key=lambda i:(-pop[i],i))[:1024];hs=set(head)
 freq_artist=collections.defaultdict(list);neighbors=collections.defaultdict(C);mem=collections.defaultdict(lambda: collections.deque(maxlen=3))
 for i in pop:freq_artist[arts[i]].append(i)
 for t,u,i in train:
  for tt,j in mem[u]:
   if t-tt<=1800 and j!=i:neighbors[j][i]+=1
  mem[u].append((t,i))
 aa={a:sorted(v,key=lambda i:(-pop[i],i))[:8] for a,v in freq_artist.items()}
 nn={i:sorted(cs,key=lambda j:(-cs[j],-pop[j],j))[:8] for i,cs in neighbors.items()}
 return pop,head,hs,aa,nn
def mk(arm,t,h,arts,res):
 pop,head,hs,aa,nn=res;p={}
 def add(v,label,quota):
  n=0
  for i in v:
   if len(p)>=256 or n>=quota:break
   if i not in p:p[i]=label;n+=1
 add(head,'popular anchor',128)
 recent=h[-96:]; artset={arts[i] for ts,i in recent}
 if arm=='A':
  # Incumbent counts 32 distinct in-head entries BEFORE dedup with global anchors.
  add(unique(i for ts,i in reversed(h) if i in hs)[:32],'recent head',32)
 else:
  if recent and t-recent[-1][0]<=1800:
   ctx=recent[-1][1];matches=[]
   for (t1,j),(t2,k) in zip(recent,recent[1:]):
    if t2-t1<=1800 and (j==ctx or arts[j]==arts[ctx]):matches.append((-(j==ctx),-t2,k))
   add((k for _,_,k in sorted(matches)),'own session successor',16)
  add(unique(i for ts,i in reversed(recent))[:32],'recent local',32)
  if arm=='C':
   seeds=unique(i for ts,i in reversed(recent))[:4]
   add(interleave([nn.get(j,[]) for j in seeds]),'global session neighbor',32)
   ars=unique(arts[i] for ts,i in reversed(recent))[:8]
   add(interleave([aa.get(a,[]) for a in ars]),'global artist index',64)
 add((i for i in head if arts[i] in artset),'head artist match',64)
 add(head,'popular fill',256)
 return p
def bootstrap(x):
 a=np.array(x,float);rng=np.random.default_rng(1741)
 means=np.concatenate([a[rng.integers(len(a),size=(50,len(a)))].mean(axis=1) for _ in range(40)])
 return [float(a.mean()),float(np.quantile(means,.025)),float(np.quantile(means,.975))]
def report(es,arts,cuts,meta,select):
 train=[x for x in es if x[0]<cuts[3]];res=prepare(train,arts);pop,head,hs,aa,nn=res
 validation=[(u,t) for t,u,i in es if cuts[3]<=t<cuts[4]]
 chosen=set(sorted(validation,key=lambda x:select(*x))[:1024])
 hist=collections.defaultdict(list);agg=collections.defaultdict(lambda:collections.defaultdict(C));struct=C();source={a:C() for a in 'ABC'}
 maxlen=C();minlen={a:99999 for a in 'ABC'};combo=C();stage=collections.defaultdict(C);rng={a:C() for a in 'ABC'};classes=collections.defaultdict(C)
 for t,u,y in es:
  h=hist[u]
  if (u,t) in chosen:
   assert not h or h[-1][0]<t
   its={i for _,i in h};ars={arts[i] for i in its};heard={i for _,i in h[-96:]}
   g=['all','cold' if not h else 'sparse' if len(h)<=3 else 'warm','new_track' if y not in its else 'repeat','new_artist' if arts[y] not in ars else 'prior_artist','in_session' if h and t-h[-1][0]<=1800 else 'first_or_long_gap']
   cl='head' if y in hs else 'other_train' if y in pop else 'local_only' if y in its else 'unseen_to_both'
   struct[cl]+=1;ceil=cl!='unseen_to_both'
   # Candidates are generated WITHOUT the heldout target; lookup happens afterward.
   pools={a:mk(a,t,h,arts,res) for a in 'ABC'};hits={a:int(y in p) for a,p in pools.items()}
   for a,p in pools.items():
    assert len(p)<=256 and not(set(p)-set(pop)-its)
    if a=='A':assert not set(p)-hs
    maxlen[a]=max(maxlen[a],len(p));minlen[a]=min(minlen[a],len(p))
    if hits[a]:source[a][p[y]]+=1
    rng[a]['empty']+=not p
    if y in p:classes[cl][a]+=1
   combo[''.join(a for a in 'ABC' if hits[a]) or 'none']+=1
   for mode in ('home','discovery'):
    vals={a:(hits[a] and (mode=='home' or y not in heard)) for a in 'ABC'}
    for z in g:
     uc=agg[(mode,z)][u];uc['n']+=1;uc['ceiling']+=int(ceil and (mode=='home' or y not in heard))
     for a,w in vals.items():uc[a]+=w
     for a in 'BC':
      stage[(mode,z,'added '+a)][cl]+=int(vals[a] and not vals['A']);stage[(mode,z,'lost '+a)][cl]+=int(vals['A'] and not vals[a])
  h.append((t,y))
 out={}
 for (mode,z),users in agg.items():
  us=sorted(users); x={a:np.array([users[u][a]/users[u]['n'] for u in us]) for a in ('A','B','C','ceiling')}
  out.setdefault(mode,{})[z]={'queries':sum(users[u]['n'] for u in us),'listeners':len(us),
   'hits':{a:sum(users[u][a] for u in us) for a in x},'macro':{a:bootstrap(v) for a,v in x.items()},
   'paired_B_minus_A':bootstrap(x['B']-x['A']),'paired_C_minus_A':bootstrap(x['C']-x['A']),'paired_C_minus_B':bootstrap(x['C']-x['B']),
   'added_and_lost_structural_counts':{k:dict(stage[(mode,z,k)]) for k in ('added B','lost B','added C','lost C')}}
 assert len(chosen)==1024 and len(agg[('home','all')])==862
 assert out['home']['all']['hits']['A']==104 and abs(out['home']['all']['macro']['A'][0]-.086717)<.00001
 assert out['discovery']['all']['hits']['A']==42
 return dict(train_events=len(train),train_tracks=len(pop),train_artists=len(aa),possible_queries=len(validation),source_prefixes=meta,eligibility_proxy='train or subject-known; real provider authorization is unknown',catalog_ceiling_classes=struct,hits_by_ceiling_class=classes,pool_size_range={a:[minlen[a],maxlen[a]] for a in 'ABC'},pool_empty=rng,hit_sources=source,overlap_pattern=combo,outcomes=out)
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--base',required=True);a=p.parse_args()
 sys.path.insert(0,str(Path(a.base).resolve()))
 from multidata import sample
 from evaluate import stable_query_key
 es,arts,cuts,meta=sample(False);assert len(meta)==5 and all(m['archive'].split('-')[0]!='2830' for m in meta)
 print(json.dumps(report(es,arts,cuts,meta,stable_query_key),sort_keys=True,indent=2))
