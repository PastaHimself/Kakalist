"""Generate this post-hoc verification from the unchanged, preregistered DQ1 fixtures."""
from pathlib import Path
src=Path("compare.rs").read_text()
a=src.index('fn call('); b=src.index('// Only',a)
soft=src[a:b].replace('fn call(', 'fn soft(').replace('};compose(Inputs','};compose_soft(Inputs')
assert soft.count('compose_soft(')==1
src=src[:b]+soft+src[b:]
needle='let equal=common(&c,lanes,k,None);'
new='''let s=soft(&c,lanes[0],lanes[1],lanes[2],k);assert!(s.starts_with(&q));let equal=common(&c,lanes,k,None);assert_eq!(s.len(),equal.len());println!("SOFT {} k={} strict={} soft={} equal={} prefix_ok=true",tag,k,q.len(),s.len(),equal.len());'''
assert src.count(needle)==1;src=src.replace(needle,new)
needle='println!("PASS:'
assert src.count(needle)==1
src=src.replace(needle,'''let mut e=c.clone();for n in 1..=12 {e[n-1].artist=123;}
 assert_eq!(soft(&e,&r,&[],&[],10),[1,2]);
 let mut e=c.clone();for n in [1,2] {e[n-1].artist=1;e[n-1].trusted_recording=Some(501);}
 e[1].hearing=Hearing::Unknown;e[2].policy=Policy::Blocked;e[3].availability=Availability::Unknown;e[4].hearing=Hearing::Heard;e[5].availability=Availability::Unavailable;e[6].policy=Policy::Unknown;e[7].artist=0;
 assert_eq!(soft(&e,&r,&[],&[],10),[9,10,11,12]); assert_eq!(soft(&c,&[99],&[99],&[99],10),[]);
 println!("PASS soft: exhausted rejects, exact alias, artist cap, not in authority catalog; strict prefix preserved for all fixed scenarios");
 println!("PASS:''')
Path("soft_run.rs").write_text(src)
