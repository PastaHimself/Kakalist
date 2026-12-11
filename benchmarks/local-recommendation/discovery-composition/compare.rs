#[path="discovery_pool.rs"] mod api;
use api::*;use std::collections::{BTreeMap,BTreeSet};
fn track(m:u32)->Entry {Entry{ media:m, trusted_recording:None,artist:m,hearing:Hearing::UnheardInLocalHistory,policy:Policy::Allowed,availability:Availability::Confirmed} }
fn snap()->Vec<Entry> {(1..=64).chain([90,91]).map(track).map(|mut x|{if x.media>=90{x.hearing=Hearing::Heard};x}).collect()}
fn call(c:&[Entry],r:&[u32],t:&[u32],l:&[u32],k:usize)->Vec<u32>{let lane=|v|Lane{origin:Origin::UserAuthoredLocal,ranked:v};compose(Inputs {local_consent:true,catalog_origin:Origin::LicensedOffline,catalog:c,recent_seed:Some(90),taste_seed:Some(91),recent:lane(r),taste:lane(t),library:lane(l),limit:k}).unwrap().iter().map(|x|x.media).collect()}
// Only for the clean disjoint-ID comparison fixtures: the canonical checks below are run separately
// on contaminated input via the exact native composer, not approximated by this favorable oracle.
fn common(c:&[Entry],lanes:[&[u32];3],k:usize,single:Option<usize>)->Vec<u32>{
 let mut out=vec![];let mut pos=[0;3];let mut used=BTreeSet::new();let mut artists=BTreeMap::new();
 loop {let len=out.len(); for l in 0..3{if single.is_some() && single!=Some(l){continue} while pos[l]<lanes[l].len(){let id=lanes[l][pos[l]];pos[l]+=1; let Some(row)=c.iter().find(|x|x.media==id) else {continue};assert_eq!(row.trusted_recording,None);
 if row.policy!=Policy::Allowed||row.hearing!=Hearing::UnheardInLocalHistory||row.availability!=Availability::Confirmed||row.artist==0||[90,91].contains(&id)||used.contains(&id)||artists.get(&row.artist).copied().unwrap_or(0)>=2{continue} used.insert(id);*artists.entry(row.artist).or_insert(0)+=1;out.push(id);break} if out.len()==k{return out}}
 if len==out.len(){break}}
 out}
fn main(){
 let c=snap();let r:Vec<u32>=(1..=20).collect();let t:Vec<u32>=(21..=40).collect();let l:Vec<u32>=(41..=60).collect();
 for k in [10,20]{for (tag,lanes) in [("full",[&r[..],&t[..],&l[..]]),("library_only",[&[][..],&[][..],&l[..]]),("recent_only",[&r[..],&[][..],&[][..]]),("sparse",[&r[..2],&t[..1],&l[..]]),("empty",[&[][..],&[][..],&[][..]])]{let q=call(&c,lanes[0],lanes[1],lanes[2],k);let equal=common(&c,lanes,k,None);let one:[usize;3]=std::array::from_fn(|i|common(&c,lanes,k,Some(i)).len());println!("{} k={} quota={} equal={} singles={:?} quota_ids={:?} equal_ids={:?}",tag,k,q.len(),equal.len(),one,q,equal);
 if tag=="full" && k==10{assert_eq!(q,[1,21,41,2,22,3,42,23,4,43]);assert_eq!(equal,[1,21,41,2,22,42,3,23,43,4]);} if tag=="library_only"{assert_eq!(q.len(),3*k/10);assert_eq!(equal.len(),k)} if tag=="recent_only"{assert_eq!(q.len(),4*k/10);assert_eq!(equal.len(),k)} if tag=="empty"{assert!(q.is_empty())} }}
 let r=[1,2,3,4,5,6,7,8,9,10,11,12];let mut a=c.clone();for id in [1,2,3,4,5] {a[id-1].artist=123}
 assert_eq!(call(&a,&r,&[],&[],10),[1,2,6,7]);let mut a=c.clone();for id in [1,2]{a[id-1].trusted_recording=Some(501);a[id-1].artist=1}a[1].hearing=Hearing::Heard;
 a[2].hearing=Hearing::Unknown;a[3].policy=Policy::Blocked;a[4].availability=Availability::Unknown;a[5].policy=Policy::Unknown;a[6].availability=Availability::Unavailable;a[7].artist=0;
 assert_eq!(call(&a,&r,&[],&[],10),[9,10,11,12]);
 let mut a=c.clone();for id in [90,91]{let row=a.iter_mut().find(|x|x.media==id).unwrap();row.trusted_recording=Some(99);row.artist=90;}
 assert_eq!(call(&a,&[1,2,3,4],&[21,22,23],&[41,42,43],10),[1,41,2,3,42,4,43]);
 let mut a=c.clone();for id in [1,2]{a[id-1].trusted_recording=Some(501);a[id-1].artist=1}
 assert_eq!(call(&a,&[1,3],&[2,4],&[1,5],10),[1,4,5,3]);
 // Account-local synthetic snapshot builder: no access to label; exclude unknown ordering and non-listen impressions.
 let produce=|events:&[(i32,bool,u32)]|{let mut p=c.clone();for &(time,is_qualified_listen,track) in events {if time<10 && is_qualified_listen {p.iter_mut().find(|e|e.media==track).unwrap().hearing=Hearing::Heard;}}call(&p,&[1,2,3],&[],&[],10)};
 assert_eq!(produce(&[]),produce(&[(10,true,1),(11,true,2),(9,false,3)]));assert_eq!(produce(&[(9,true,1)]),[2,3]);
 println!("PASS: artist cap, trusted alias heard, blocked/unknown/availability, duplicate seed and multi-lane alias dedupe, strict as-of event construction and exposure exclusion");
}
