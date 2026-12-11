"""Chronological offline ranking audit. --test requires frozen candidate before invocation."""
import argparse,collections,hashlib,json,math,sys
import numpy as np
from multidata import sample
from models import Models,SEED
METRICS=('ndcg10','recall10','recall20','mrr','artist_diversity10','novelty10')
def stable_query_key(u,t):
    return int.from_bytes(hashlib.blake2b(f'q/{u}/{t}'.encode(),digest_size=12).digest(),'big')
def query_cohorts(hist,t,i,arts):
    n=len(hist);prioritems={j for _,j in hist};hista=[arts[j] for _,j in hist]
    tags=['all','cold' if n==0 else 'sparse' if n<=3 else 'warm','item_repeat' if i in prioritems else 'item_new','artist_repeat' if arts[i] in hista else 'artist_new']
    if hist and t-hist[-1][0]<=1800:tags.append('in_session')
    if n>=13 and set(hista[-3:]).isdisjoint(hista[-13:-3]):tags.append('observed_shift_proxy')
    return tags
def measure(rank,target,artists,pop,total_pop):
    ranks=np.asarray(rank);assert len(ranks)==len(np.unique(ranks))
    pos=np.flatnonzero(ranks==target);r=int(pos[0])+1 if len(pos) else 0
    top=ranks[:10]; div=len({artists[int(ix)] for ix in top})/10
    nv=sum(-math.log2(pop[ix]/total_pop) for ix in top)/10
    return (1/math.log2(1+r) if 0<r<=10 else 0.,float(0<r<=10),float(0<r<=20),1/r if r else 0.,div,nv)
def bootstrap(deltas,seed=SEED):
    ds=np.asarray(deltas);rng=np.random.default_rng(seed)
    means=np.concatenate([ds[rng.integers(len(ds),size=(50,len(ds)))].mean(axis=1) for _ in range(40)])
    return [float(ds.mean()),*map(float,np.quantile(means,[.025,.975]))]
def main():
  p=argparse.ArgumentParser();p.add_argument('--test',action='store_true');p.add_argument('--frozen-baseline');a=p.parse_args()
  if a.test and not a.frozen_baseline: raise SystemExit('A frozen validation-selected baseline is required for a test run.')
  es,arts,cuts,meta=sample(a.test);train=[e for e in es if e[0]<cuts[3]]
  model=Models(train,arts);start=cuts[4] if a.test else cuts[3];end=cuts[5] if a.test else cuts[4]
  possible=[(u,t) for t,u,i in es if start<=t<end]
  chosen=set(sorted(possible,key=lambda k:stable_query_key(*k))[:1024])
  def row_store():return collections.defaultdict(list)
  obs=collections.defaultdict(lambda:collections.defaultdict(row_store)); cov=collections.defaultdict(set)
  reach=collections.defaultdict(list);hist=collections.defaultdict(list)
  novelty_matches=collections.Counter();pop=model.pop;tot=pop.sum()
  for t,u,i in es:
    h=hist[u]
    if (u,t) in chosen:
      assert not h or h[-1][0]<t
      g=query_cohorts(h,t,i,arts);target=model.idx.get(i,-1);outputs=model.predict(h,t,arts)
      for z in g:reach[z].append((u,int(target>=0)))
      for name,rank in outputs.items():
        vec=measure(rank,target,model.a,pop,tot)
        for z in g:
          obs[z][name][u].append(vec)
        cov[name].update(rank[:10])
      for d in (32,64):
        if tuple(outputs[f'i2v{d}'][:10])==tuple(outputs[f'i2v{d}_q8'][:10]):novelty_matches[d]+=1
    h.append((t,i))
  summary={};bycohort={}
  for g,names in obs.items():
    mm={};peruser={};users=sorted(next(iter(names.values())))
    for name in sorted(names):
      peruser[name]=np.asarray([np.mean(names[name][u],axis=0) for u in users])
      mm[name]={k:float(v) for k,v in zip(METRICS,peruser[name].mean(axis=0))}
      if g=='all':
        mm[name]['catalog_coverage10']=len(cov[name])/model.size
        mm[name]['micro_ndcg10']=float(np.mean([m[0] for rs in names[name].values() for m in rs]))
    if g=='all':best=a.frozen_baseline if a.test else sorted(mm,key=lambda n:(-mm[n]['ndcg10'],n))[0]
    bycohort[g]=(mm,peruser)
  for g,(mm,peruser) in bycohort.items():
    pairs=reach[g];d=collections.defaultdict(list)
    for u,v in pairs:d[u].append(v)
    summary[g]={'queries':len(pairs),'listeners':len(d),'eligible_micro':sum(v for _,v in pairs)/len(pairs),'eligible_macro':float(np.mean([np.mean(v) for v in d.values()])),
      'scores':mm,'paired_delta_ndcg10_vs_frozen_reference':{n:bootstrap(v[:,0]-peruser[best][:,0]) for n,v in peruser.items()}}
  report={'split':'test' if a.test else 'validation','dataset_prefixes':meta,'train_rows':len(train),'train_listeners':len({u for _,u,_ in train}),'train_tracks':len({i for _,_,i in train}),'model_diagnostics':model.diagnostics,
    'queries':len(chosen),'possible':len(possible),'fixed_reference':best,'same_top10_float_and_dequantized':dict(novelty_matches),'cohorts':summary}
  print(json.dumps(report,indent=2,sort_keys=True))
if __name__=='__main__':main()
