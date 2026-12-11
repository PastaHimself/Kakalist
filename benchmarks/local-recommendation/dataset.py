"""CC0 bounded data reader. No persisted raw data, no user-specific endpoints."""
import collections, contextlib, datetime, hashlib, io, json, os, re, subprocess, tarfile, unicodedata, urllib.request, urllib.parse
URL='https://ftp.musicbrainz.org/pub/musicbrainz/listenbrainz/incremental/listenbrainz-dump-2835-20261208-000002-incremental/listenbrainz-listens-dump-2835-20261208-000002-incremental.tar.zst'
CAP=16*1024*1024
LIMIT=100000
def key(domain,s):
    return int.from_bytes(hashlib.blake2b((domain+'\0'+s).encode(),digest_size=12).digest(),'big')
def norm(s): return unicodedata.normalize("NFC",s).strip().casefold() if isinstance(s,str) else ''
def extract():
    req=urllib.request.Request(URL,headers={'Range':f'bytes=0-{CAP-1}','Accept-Encoding':'identity','User-Agent':'Kakalist-independent-benchmark/1'})
    with urllib.request.urlopen(req,timeout=60) as con:
        cr=con.getheader('Content-Range','')
        if con.status!=206 or not re.fullmatch(fr'bytes 0-{CAP-1}/[0-9]+',cr): raise ValueError(f'Range not honored: {con.status} {cr}')
        data=con.read(CAP+1)
        if len(data)!=CAP: raise ValueError('Wrong prefix size')
    sha=hashlib.sha256(data).hexdigest()
    stats=collections.Counter()
    arts={};events=[]
    fd=os.memfd_create('cc0-prefix');os.write(fd,data);os.lseek(fd,0,os.SEEK_SET);del data
    with os.fdopen(fd,'rb') as src, subprocess.Popen(['zstd','-dcq'],stdin=src,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL) as p:
        try:
            with tarfile.open(fileobj=p.stdout,mode='r|') as tf:
                for m in tf:
                    if not m.isfile() or not m.name.endswith('/listens/0.listens'):continue
                    f=tf.extractfile(m)
                    try:
                        for line in f:
                            if not line.endswith(b'\n'): break
                            if len(line)>1024*1024: continue
                            stats['complete']+=1
                            j=json.loads(line);md=j.get('track_metadata') or {};add=md.get('additional_info') or {}
                            u=j.get('user_name');t=j.get('listened_at',j.get('timestamp'));a=norm(md.get('artist_name'));song=norm(md.get('track_name'))
                            if isinstance(u,str) and u and isinstance(t,int) and 0<t<=1796688002 and a and song:
                                uid=key('u',u);i=key('track',json.dumps([a,song],ensure_ascii=False,separators=(',',':')));art=key('art',a)
                                arts[i]=art;events.append((t,uid,i))
                                url=add.get('origin_url')
                                if isinstance(url,str) and len(url)<4000:
                                    try:
                                        split=urllib.parse.urlsplit(url)
                                        ids=urllib.parse.parse_qs(split.query).get('v',[])
                                        if split.scheme=='https' and split.netloc.lower()=='music.youtube.com' and split.path=='/watch' and len(ids)==1 and re.fullmatch('[A-Za-z0-9_-]{11}',ids[0]):
                                            stats['strict_reported_ytm_watch_rows']+=1
                                    except ValueError: pass
                            else: stats['excluded_invalid']+=1
                            if stats['complete']>=LIMIT:break
                    except tarfile.ReadError: pass # partial archive intentionally; never interpret incomplete JSON
                    break
        finally:
            p.stdout.close()
            if p.poll() is None:p.terminate()
            p.wait()
    groups=collections.defaultdict(set)
    for t,u,i in events:groups[(t,u)].add(i)
    unamb=sorted((t,u,next(iter(ids))) for (t,u),ids in groups.items() if len(ids)==1)
    stats['duplicate_rows']=len(events)-sum(map(len,groups.values()))
    stats['excluded_same_instant_different_items']=sum(len(s) for s in groups.values() if len(s)>1)
    if len(unamb)<200:raise ValueError(f'Insufficient rows: {len(unamb)}, check dump schema; counters {dict(stats)}')
    return unamb,arts,dict(prefix_sha256=sha,raw_rows=dict(stats))
if __name__=='__main__':
    es,art,stats=extract()
    tcounts=collections.Counter(i for _,_,i in es); users=collections.Counter(u for _,u,_ in es)
    def ts(t):return datetime.datetime.fromtimestamp(t,datetime.timezone.utc).isoformat()
    print(json.dumps({**stats,'used_rows':len(es),'users':len(users),'items':len(tcounts),'artists':len(set(art.values())),'largest_user_frac':max(users.values())/len(es),'time_summary':[ts(es[int((len(es)-1)*q)][0]) for q in (0,.05,.5,.7,.85,.95,1)]},sort_keys=True,indent=2))
