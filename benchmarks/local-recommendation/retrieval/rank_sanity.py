"""One fixed validation-only 2x2 reranking diagnostic. No raw outputs, production writes or weights."""
import argparse,collections,contextlib,json,math,sys,subprocess
from pathlib import Path
import numpy as np
from retrieval import prepare,mk,bootstrap
def words(p,h,arts,pop,t):
 h=h[-96:]; ids=sorted(set(p)|{i for _,i in h}); k={i:n+1 for n,i in enumerate(ids)}
 aa={a:n+1 for n,a in enumerate(sorted({arts[i] for i in ids}))}
 assert len(ids)<=352 and all(ts<t for ts,_ in h)
 return [1,t,1,10,len(p),len(h),0]+[v for i in p for v in (k[i],aa[arts[i]],0,min(65535,pop[i]),0)]+[v for ts,i in h for v in (k[i],aa[arts[i]],0,5,ts)]
def scorer_old(proc,p,h,arts,pop,t):
 proc.stdin.write('\t'.join(map(str,words(p,h,arts,pop,t)))+'\n');proc.stdin.flush()
 line=proc.stdout.readline()
 if not line or line.strip()=='ERR':raise RuntimeError('Native baseline rejected numeric snapshot')
 out=[p[int(ix)] for ix in line.split()]
 seeds=list(dict.fromkeys(i for _,i in reversed(h[-96:])))[:32]; ss=set(seeds);sa={arts[i] for i in ss}
 proxy=sorted((i for i in p if i not in ss),key=lambda i:(-(arts[i] in sa),-min(65535,pop[i]),i))[:10]
 if out!=proxy:raise RuntimeError('Native-vs-independent parity failure')
 return out
def scorer_replay(p,h,pop):
 recent=h[-96:]; c=collections.Counter(i for _,i in recent);ts={i:t for t,i in recent}
 return sorted(p,key=lambda i:(-c[i],-ts.get(i,0),-pop[i],i))[:10]
def stats(rank,y,seen,seen_a,arts):
 r=rank.index(y)+1 if y in rank else None
 return (1/math.log2(1+r) if r else 0.,float(r is not None),1./r if r else 0.,sum(i in seen for i in rank)/10,sum(arts[i] not in seen_a for i in rank)/10,len({arts[i] for i in rank})/10)
def report(es,arts,cuts,meta,select,proc):
 train=[x for x in es if x[0]<cuts[3]];res=prepare(train,arts);pop=res[0];vs=[(u,t) for t,u,i in es if cuts[3]<=t<cuts[4]];qs=set(sorted(vs,key=lambda x:select(*x))[:1024])
 hist=collections.defaultdict(list);cube=collections.defaultdict(lambda:collections.defaultdict(lambda:collections.defaultdict(list)))
 for t,u,y in es:
  h=hist[u]
  if (u,t) in qs:
   its={i for _,i in h};ars={arts[i] for i in its};gs=['all','repeat' if y in its else 'new_track','prior_artist' if arts[y] in ars else 'new_artist','cold' if not h else 'sparse' if len(h)<=3 else 'warm']
   for a in ('A','B'):
    pool=list(mk(a,t,h,arts,res))
    for n,r in [('seed',scorer_old(proc,pool,h,arts,pop,t)),('replay',scorer_replay(pool,h,pop))]:
     z=stats(r,y,its,ars,arts);assert len(r)==10 and len(set(r))==10
     for g in gs:cube[g][a+'_'+n][u].append(z)
  h.append((t,y))
 out={}
 for g,arms in cube.items():
  us=sorted(next(iter(arms.values())));scores={};mat={}
  for n,byu in arms.items():
   mat[n]=np.array([np.mean(byu[u],axis=0) for u in us])
   scores[n]={'macro':dict(zip(['ndcg10','recall10','mrr10','top10_repeat_rate','top10_new_artist_rate','top10_artist_diversity'],map(float,mat[n].mean(axis=0)))),'absolute_hits10':sum(int(z[1]) for v in byu.values() for z in v)}
  deltas={}
  for x,y in [('B_seed','A_seed'),('B_replay','A_replay'),('A_replay','A_seed'),('B_replay','B_seed')]:
   deltas[x+' minus '+y]={k:bootstrap(mat[x][:,j]-mat[y][:,j]) for j,k in enumerate(['ndcg10','recall10'])}
  out[g]=dict(queries=sum(len(v) for v in next(iter(arms.values())).values()),listeners=len(us),scores=scores,paired=deltas)
 return dict(source_prefixes=meta,ranking='RS1',outcomes=out)
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--base',required=True);p.add_argument('--runner',required=True);a=p.parse_args()
 sys.path.insert(0,str(Path(a.base).resolve()));from multidata import sample;from evaluate import stable_query_key
 es,arts,cuts,meta=sample(False);assert len(meta)==5 and all(x['archive'].split('-')[0]!='2830' for x in meta)
 with subprocess.Popen([a.runner,'--baseline'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1) as proc:
  try:r=report(es,arts,cuts,meta,stable_query_key,proc)
  finally:proc.stdin.close()
 print(json.dumps(r,sort_keys=True,indent=2))
