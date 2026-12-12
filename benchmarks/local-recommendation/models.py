"""Small independent implementations in NumPy, trained only on earlier events.
Not Android production algorithms. No model parameters are saved or transferred."""
from collections import Counter,defaultdict
import numpy as np
SEED=1741
def segment(seq):
    sessions=[];s=[];prev=None
    for t,i in seq:
        if prev is not None and t-prev>1800:
            sessions.append(s);s=[]
        s.append((t,i));prev=t
    if s:sessions.append(s)
    return sessions
def sigmoid(x):
    return 1/(1+np.exp(-np.clip(x,-30,30)))
def q8(a):
    s=np.maximum(np.max(np.abs(a),axis=1,keepdims=True),1e-10)/127
    return (np.rint(a/s).clip(-127,127).astype(np.int8),s.astype(np.float32))
def dq8(q):
    v,s=q;return v.astype(np.float32)*s
def fold(V,counts):
    D=V.shape[1]; ix=np.fromiter(counts.keys(),dtype=int); values=np.fromiter(counts.values(),dtype=float)
    if not len(ix):return np.zeros(D)
    y=V[ix]; extra=20.*values
    return np.linalg.solve(V.T@V+(y.T*extra)@y+.1*np.eye(D),(1+extra)@y)
def fit_als(byuser,size):
    rng=np.random.default_rng(SEED); D=16
    V=rng.normal(0,.01,(size,D));X=rng.normal(0,.01,(len(byuser),D))
    up=[Counter(i for t,i in seq if i>=0) for seq in byuser]
    ip=[{} for _ in range(size)]
    for u,c in enumerate(up):
        for i,k in c.items():ip[i][u]=k
    # Fixed 5 full Hu–Koren–Volinsky ALS sweeps. Precompute covariance once per half-sweep.
    def update(dst,src,rows):
        cov=src.T@src+.1*np.eye(D)
        for t,c in enumerate(rows):
            if not c:dst[t].fill(0);continue
            ix=np.fromiter(c,dtype=int);extra=20.*np.fromiter(c.values(),dtype=float); y=src[ix]
            dst[t]=np.linalg.solve(cov+(y.T*extra)@y,(1+extra)@y)
    for it in range(5):update(X,V,up);update(V,X,ip)
    return V
def fit_sgns(sessions,pop,dim):
    rng=np.random.default_rng(SEED);size=len(pop);noise=np.power(pop,.75);noise=noise/noise.sum()
    X=rng.uniform(-.5/dim,.5/dim,(size,dim)).astype('f')
    Y=np.zeros((size,dim),dtype='f')
    pairs=[]
    for l in sessions:
        for at,(_,i) in enumerate(l):
            if i<0:continue
            for b in range(max(0,at-3),min(len(l),at+4)):
                j=l[b][1]
                if b!=at and j>=0:pairs.append((i,j))
    rng.shuffle(pairs)
    # Genuine logistic SGNS; positive/negative contexts are separate embedding tables.
    # Sample 5 negatives, rejecting accidental true context.
    cdf=np.cumsum(noise)
    for step,(i,j) in enumerate(pairs):
        neg=np.searchsorted(cdf,rng.random(5));bad=neg==j
        while np.any(bad):
            neg[bad]=np.searchsorted(cdf,rng.random(int(np.sum(bad))));bad=neg==j
        ys=np.concatenate(([j],neg)); xi=X[i].copy();yi=Y[ys].copy()
        grad=-sigmoid(yi@xi);grad[0]+=1
        lr=.025*max(.05,1-step/max(1,len(pairs)))
        X[i]+=lr*(grad@yi);np.add.at(Y,ys,lr*grad[:,None]*xi)
    return X,Y,len(pairs)
class Models:
  def __init__(self,train,arts):
    freqs=Counter(i for t,u,i in train)
    self.cat=sorted(freqs,key=lambda i:(-freqs[i],i))[:1024]
    self.idx={i:k for k,i in enumerate(self.cat)}
    self.pop=np.array([freqs[i] for i in self.cat],dtype=float);self.a=[arts[i] for i in self.cat]
    self.size=len(self.cat);assert self.size>20
    # Popularity tie-break within any candidate score; next stable tie is opaque ascending ID.
    self.ids=np.array(range(self.size));self.byartist=defaultdict(list)
    for i,art in enumerate(self.a):self.byartist[art].append(i)
    byuser=defaultdict(list)
    for t,u,i in train:byuser[u].append((t,self.idx.get(i,-1)))
    users=list(byuser.values());ss=[s for seq in users for s in segment(seq)]
    # Cosine binary user-item co-occurrence; per-user set prevents a single repeat from double counting.
    co=np.zeros((self.size,self.size),dtype='f')
    for us in users:
        uniq=sorted({i for _,i in us if i>=0})
        if uniq:co[np.ix_(uniq,uniq)]+=1
    norm=np.sqrt(np.maximum(co.diagonal().copy(),1));co/=norm[:,None]*norm[None,:]
    np.fill_diagonal(co,0)
    # ItemKNN: keep 32 strongest neighbors for each item including deterministic tie-breaks.
    for i,scores in enumerate(co):
        keep=np.lexsort((self.ids,-scores))[:32];vals=scores[keep].copy();scores.fill(0);scores[keep]=vals
    self.knn=co
    self.sets=[];self.inv=defaultdict(list)
    for s in ss:
        uniq=sorted({i for _,i in s if i>=0})
        if not uniq:continue
        pos=len(self.sets);self.sets.append(uniq)
        for i in uniq:self.inv[i].append(pos)
    self.als=fit_als(users,self.size)
    self.emb={};npairs=0
    for D in (32,64):
        x,y,n=fit_sgns(ss,self.pop,D);npairs=n
        self.emb[D]=(x,y,dq8(q8(x)),dq8(q8(y)))
    self.diagnostics={'sgns_positive_pairs':npairs,'training_sessions_nonempty_in_catalog':len(self.sets),'size':self.size,'sgns_int8_bytes':{str(d):2*self.size*(d+4) for d in self.emb}}
  def rank(self,scores):
    # self.cat index already sorted by frequency, opaque id. Stable sort for exact tied scores.
    return np.argsort(-scores,kind='stable')
  def predict(self,hist,t,arts):
    # Hist tuples include all prior items; missing catalog entries remain temporal boundaries.
    src=[(z,self.idx.get(i,-1)) for z,i in hist];inside=[i for _,i in src if i>=0];cnt=Counter(inside)
    pop=list(range(self.size));out={'pop':pop}
    # Lacking explicit likes, use last 32 distinct in-catalog heard items as a seed proxy.
    seed=list(dict.fromkeys(reversed(inside)))[:32];ss=set(seed);sa={self.a[i] for i in ss}
    out['local_seed_proxy']=[i for i in pop if self.a[i] in sa and i not in ss]+[i for i in pop if self.a[i] not in sa and i not in ss]
    rep=np.zeros(self.size);ago=np.zeros(self.size)
    for tt,i in src:
        if i>=0:rep[i]+=1;ago[i]=tt
    out['personal_replay']=np.lexsort((self.ids,-ago,-rep))
    if not cnt:
        for name in ('itemknn','sessionknn','ials','i2v32','i2v32_q8','i2v64','i2v64_q8'):out[name]=pop
        return out
    last=inside[-10:]
    out['itemknn']=self.rank(self.knn[last].sum(axis=0))
    cur=[];prev=t
    for ts,i in reversed(src):
        if prev-ts>1800:break
        if i>=0:cur.append(i)
        prev=ts
    srcset=set(cur);weights=Counter(k for item in srcset for k in self.inv[item])
    best=sorted(((overlap/(len(srcset)*len(self.sets[k]))**.5,k) for k,overlap in weights.items()),key=lambda z:(-z[0],z[1]))[:32]
    sk=np.zeros(self.size)
    for sim,k in best:sk[self.sets[k]]+=sim
    out['sessionknn']=self.rank(sk)
    out['ials']=self.rank(self.als@fold(self.als,cnt))
    for D,(x,y,xq,yq) in self.emb.items():
        out[f'i2v{D}']=self.rank(y@x[inside[-3:]].mean(axis=0))
        out[f'i2v{D}_q8']=self.rank(yq@xq[inside[-3:]].mean(axis=0))
    return out
