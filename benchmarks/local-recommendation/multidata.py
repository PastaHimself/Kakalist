import collections,datetime,hashlib,json,sys
import dataset as d
FILES=['2818-20261130-000002','2820-20261201-000003','2824-20261202-000003','2826-20261203-000002','2828-20261204-000003','2830-20261205-000003']
# Pin the official live mirror prefixes already used in development. A changed
# file is a different dataset; never silently rerun against it or publish raw rows.
PINNED_PREFIX=[
 'bc56753da2d84ecb527672d2990f9b2fdcca15131e1f9d3627801286a56215c1',
 '213d5f5cdf4e07b048785ff4e4142a1257581c664e0ffd759ea26a9b8f8f61a4',
 'cd66dda3bf509e297053e00cd91daae252083cd51e51a17a44da3ef0c68af509',
 'c0780f25180b5cc3b55372ae01a09834484790ceaf7a81f5b2367edc87633af9',
 '6af8a511728559eb7fb04b91c7903f151e50c5c4f4b7164dcef7a9aa126e18f0',
]
def sample(test=False):
    es=[];ats={};counts=[];cuts=[]
    for idx,name in enumerate(FILES[:6 if test else 5]):
        dump=f'listenbrainz-dump-{name}-incremental'
        d.URL=f'https://ftp.musicbrainz.org/pub/musicbrainz/listenbrainz/incremental/{dump}/listenbrainz-listens-dump-{name}-incremental.tar.zst'
        d.CAP=8*1024*1024; d.LIMIT=60000
        rows,artists,info=d.extract()
        if idx<len(PINNED_PREFIX) and info['prefix_sha256']!=PINNED_PREFIX[idx]:raise ValueError('Public archive prefix changed; refusing a different dataset')
        end=int(datetime.datetime.strptime(name.split('-')[1],'%Y%m%d').replace(tzinfo=datetime.timezone.utc).timestamp())
        seen=collections.Counter();n=0;prior=0
        for t,u,i in rows:
            if not (end-86400<=t<end):continue
            prior+=1
            if seen[u]>=40:continue
            es.append((t,u,i));ats[i]=artists[i];seen[u]+=1;n+=1
        counts.append({'archive':name,'prefix_sha256':info['prefix_sha256'],'raw':info['raw_rows']['complete'],'unambiguous':len(rows),'in_24h':prior,'kept':n,'listeners':len(seen),'largest_share':max(seen.values(),default=0)/max(1,n),'strict_canonical_ytm_watch_rows_in_raw':info['raw_rows'].get('strict_reported_ytm_watch_rows',0)})
        cuts.append(end);del rows,artists
    assert es==sorted(es)
    return es,ats,cuts,counts
if __name__=='__main__':
    es,art,cuts,meta=sample();print(json.dumps(meta,indent=2));
