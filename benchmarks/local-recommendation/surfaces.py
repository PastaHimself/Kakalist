"""Surface-matched public-data office experiment; not an app service."""
import argparse,collections,contextlib,hashlib,json,math,os,subprocess
import numpy as np
from evaluate import stable_query_key,query_cohorts,measure,bootstrap,METRICS
from multidata import sample
from models import Models
SURFACES=('home','mix','discovery','autoplay','home_common_no_seeds')
def pool_for(m,h,arts):
    # The source order is frozen and all labels are hidden from this function.
    p=dict.fromkeys(range(min(m.size,128)))
    heard=[m.idx.get(i,-1) for _,i in h]
    hr=list(dict.fromkeys(i for i in reversed(heard) if i>=0))[:32]
    p.update(dict.fromkeys(hr))
    a={arts[i] for _,i in h[-96:]}; extra=0
    for v in m.ids:
        v=int(v)
        if extra>=64:break
        if v not in p and m.a[v] in a:p[v]=None;extra+=1
    for v in range(m.size):
        if len(p)>=256:break
        p[v]=None
    return list(p)[:256]
def context(m,h,arts,p,t):
    obs=h[-96:];ids=sorted({m.cat[v] for v in p}|{i for _,i in obs})
    # Explicit, per-request bijection; production receives no dataset hashes.
    tk={i:k for k,i in enumerate(ids,1)};ar={i:k for k,i in enumerate(sorted({arts[i] for i in ids}),1)}
    cs=[w for v in p for w in (tk[m.cat[v]],ar[m.a[v]],0,int(m.pop[v]),0)]
    ev=[w for ts,i in obs for w in (tk[i],ar[arts[i]],0,5,ts)]
    assert len(tk)<=352 and len(ar)<=352 and all(ts<t for ts,i in obs)
    return cs+ev,obs
def eligibility(m,p,obs,s):
    if s=='discovery':block={i for _,i in obs}
    elif s=='autoplay':block=set(list(dict.fromkeys(i for _,i in reversed(obs)))[:3])
    elif s=='home_common_no_seeds':block=set(list(dict.fromkeys(i for _,i in reversed(obs)))[:32])
    else:block=set()
    return {v for v in p if m.cat[v] not in block}
def exact_rank(proc,words,p):
    proc.stdin.write('\t'.join(map(str,words))+'\n');proc.stdin.flush()
    line=proc.stdout.readline()
    if not line or line.strip()=='ERR':raise RuntimeError('Rust adapter rejected preregistered numeric frame')
    ids=list(map(int,line.split()))
    if len(set(ids))!=len(ids) or any(v<0 or v>=len(p) for v in ids) or len(ids)>20:raise ValueError('Malformed ranking')
    return [p[v] for v in ids]
def main():
  ap=argparse.ArgumentParser();ap.add_argument('--runner',required=True);ap.add_argument('--native-old',action='store_true');ap.add_argument('--familiar',action='store_true');ap.add_argument('--test',action='store_true');ap.add_argument('--frozen-reference-json');a=ap.parse_args()
  refs={}
  if a.test:
    if not a.frozen_reference_json:raise SystemExit('Specify frozen validation result file')
    with open(a.frozen_reference_json) as f:refs=json.load(f)['best']
  es,arts,cuts,meta=sample(a.test); train=[e for e in es if e[0]<cuts[3]];m=Models(train,arts);start=cuts[4] if a.test else cuts[3];end=cuts[5] if a.test else cuts[4]
  possible=[(u,t) for t,u,i in es if start<=t<end];chosen=set(sorted(possible,key=lambda k:stable_query_key(*k))[:1024])
  hist=collections.defaultdict(list);cube=collections.defaultdict(lambda: collections.defaultdict(lambda:collections.defaultdict(lambda:collections.defaultdict(list))))
  # grouped user/query vectors never written to disk, not even hashed user IDs.
  reach=collections.defaultdict(lambda:collections.defaultdict(lambda:collections.defaultdict(list)));cov=collections.defaultdict(set); empty=collections.Counter(); maxpool=0
  measures=tuple(x if x!='mrr' else 'mrr20' for x in METRICS)+('unheard_tracks_at10','unheard_artists_at10',)
  def spawn(cmd):return subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
  proc=spawn([a.runner]+(['--familiar'] if a.familiar else []));bc=spawn([a.runner,'--baseline']) if a.native_old else None
  try:
   for t,u,i in es:
    h=hist[u]
    if (u,t) in chosen:
      groups=query_cohorts(h,t,i,arts);target=m.idx.get(i,-1); p=pool_for(m,h,arts); body,obs=context(m,h,arts,p,t)
      allr=m.predict(h,t,arts);del allr['local_seed_proxy']
      ah=collections.Counter(arts[j] for _,j in obs);ahscores=[ah[m.a[v]] for v in m.ids]
      allr['artist_frequency']=m.rank(np.asarray(ahscores))
      past_item={j for _,j in h};past_artist={arts[j] for j in past_item}
      for sid,s in enumerate(SURFACES,1):
        ep=eligibility(m,p,obs,s); ep_list=[v for v in p if v in ep]; empty[s]+=int(not ep_list); maxpool=max(maxpool,len(p))
        wsid=sid if sid<=4 else 1
        eb,_=context(m,h,arts,ep_list,t)
        eword=[1,t,wsid,20,len(ep_list),len(obs),0]+eb
        word=[1,t,wsid,20,len(p),len(obs),0]+body
        rks={'adaptive':exact_rank(proc,eword,ep_list) if s=='home_common_no_seeds' else exact_rank(proc,word,p)}
        # Resolve 32 most recent positive-proxy tracks including off-pool context.
        rawseeds=list(dict.fromkeys(i for _,i in reversed(obs)))[:32]; artset={arts[i] for i in rawseeds};sset=set(rawseeds)
        lp=sorted((v for v in ep if m.cat[v] not in sset),key=lambda v:(-int(m.a[v] in artset),-m.pop[v],m.cat[v]))
        if bc:
          rks['existing_local']=exact_rank(bc,eword,ep_list)
          if rks['existing_local']!=lp[:20]:raise RuntimeError('Baseline parity failed')
        else:rks['existing_local_seed_proxy']=lp[:20]
        for n,r in allr.items():rks[n]=[int(v) for v in r if v in ep][:20]
        if len(rks['adaptive'])!=min(20,len(ep)) or not set(rks['adaptive']).issubset(ep):raise ValueError('Policy/eligibility mismatch')
        for g in groups:reach[s][g][u].append(int(target in ep))
        for name,r in rks.items():
          vec=measure(r,target,m.a,m.pop,m.pop.sum())
          ue=sum(m.cat[v] not in past_item for v in r[:10])/10;ua=sum(m.a[v] not in past_artist for v in r[:10])/10
          vec=vec+(ue,ua);cov[(s,name)].update(r[:10])
          for g in groups:cube[s][g][name][u].append(vec)
          if target in ep:cube[s]['eligible_only'][name][u].append(vec)
    h.append((t,i))
  finally:
   for q in (proc,bc):
    if q is not None:q.stdin.close();q.wait(timeout=10)
  results={}
  for s in SURFACES:
    results[s]={}
    for g,byname in cube[s].items():
      us=sorted(next(iter(byname.values())));scores={};per={}
      for n,urows in byname.items():
        per[n]=np.array([np.mean(urows[u],axis=0) for u in us])
        scores[n]={k:float(v) for k,v in zip(measures,per[n].mean(axis=0))}
        scores[n]['micro_ndcg10']=float(np.mean([x[0] for rs in urows.values() for x in rs]))
        if g=='all':scores[n]['catalog_coverage10']=len(cov[(s,n)])/m.size
      if g=='all' and not a.test:refs[s]=sorted((n for n in scores if n!='adaptive'),key=lambda n:(-scores[n]['ndcg10'],n))[0]
      base=refs[s]
      results[s][g]={'queries':sum(len(v) for v in next(iter(byname.values())).values()),'listeners':len(us),'scores':scores,'paired_ndcg10_vs':{n:bootstrap(per['adaptive'][:,0]-v[:,0]) for n,v in per.items() if n!='adaptive'}}
      if g!='eligible_only':
        r=reach[s][g];results[s][g]['reachable_macro']=float(np.mean([np.mean(x) for x in r.values()]));results[s][g]['reachable_micro']=sum(map(sum,r.values()))/sum(map(len,r.values()))
  out=dict(split='test' if a.test else 'validation',source_prefixes=meta,train_samples=len(train),queries=len(chosen),total_query_population=len(possible),best=refs,candidate='familiar' if a.familiar else 'adaptive',empty_eligible_queries=dict(empty),max_pool_observed=maxpool,model_diagnostics=m.diagnostics,surfaces=results)
  print(json.dumps(out,sort_keys=True,indent=2))
if __name__=='__main__':main()
