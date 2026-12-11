use kakalist_player::recommend::discovery_pool::*;
fn row(media: u32) -> Entry {
    Entry {
        media,
        trusted_recording: None,
        artist: media,
        hearing: Hearing::UnheardInLocalHistory,
        policy: Policy::Allowed,
        availability: Availability::Confirmed,
    }
}
fn lane(ids: &[u32]) -> Lane<'_> {
    Lane {
        origin: Origin::UserAuthoredLocal,
        ranked: ids,
    }
}
fn frame<'a>(c: &'a [Entry], r: &'a [u32], t: &'a [u32], l: &'a [u32]) -> Inputs<'a> {
    Inputs {
        local_consent: true,
        catalog_origin: Origin::LicensedOffline,
        catalog: c,
        recent_seed: Some(1),
        taste_seed: Some(2),
        recent: lane(r),
        taste: lane(t),
        library: lane(l),
        limit: 10,
    }
}
fn ids(f: Inputs<'_>) -> Vec<u32> {
    compose(f).unwrap().into_iter().map(|p| p.media).collect()
}

#[test]
fn exact_quota_source_order_and_shortage() {
    let c: Vec<_> = (1..=30).map(row).collect();
    let r = [5, 4, 3, 6, 7];
    let t = [10, 9, 8, 11];
    let l = [23, 21, 24, 22];
    let actual = compose(frame(&c, &r, &t, &l)).unwrap();
    let expected = [
        (5, Source::Recent),
        (10, Source::Taste),
        (23, Source::Library),
        (4, Source::Recent),
        (9, Source::Taste),
        (3, Source::Recent),
        (21, Source::Library),
        (8, Source::Taste),
        (6, Source::Recent),
        (24, Source::Library),
    ];
    assert!(actual.iter().map(|p| (p.media, p.source)).eq(expected));
    let mut reversed = c.clone();
    reversed.reverse();
    assert_eq!(compose(frame(&reversed, &r, &t, &l)).unwrap(), actual);
    assert_eq!(ids(frame(&c, &[], &[], &l)), vec![23, 21, 24]);
}
#[test]
fn known_only_gates_aliases_and_artist_cap() {
    let mut c: Vec<_> = (1..=16).map(row).collect();
    // Two trusted aliases of one recording; hearing propagates even from an out-of-lane row.
    c[2].trusted_recording = Some(88);
    c[3].trusted_recording = Some(88);
    c[3].artist = 3;
    c[3].hearing = Hearing::Heard;
    c[4].availability = Availability::Unknown;
    c[5].policy = Policy::Blocked;
    c[6].policy = Policy::Unknown;
    c[7].artist = 0;
    c[8].hearing = Hearing::Unknown;
    c[9].artist = 10;
    c[10].artist = 10;
    c[11].artist = 10;
    c[12].trusted_recording = Some(4);
    c[13].trusted_recording = Some(4);
    c[13].artist = 13;
    c[14].availability = Availability::Unavailable;
    let r = [0, 999, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    assert_eq!(ids(frame(&c, &r, &[], &[])), vec![10, 11, 13, 16]);
}
#[test]
fn distinct_seed_provenance_and_exact_namespaces() {
    let mut c: Vec<_> = (1..=12).map(row).collect();
    c[0].trusted_recording = Some(100);
    c[1].trusted_recording = Some(100);
    c[1].artist = 1;
    c[2].trusted_recording = Some(4); // NOT identical to unaliased media 4.
    assert_eq!(ids(frame(&c, &[2, 3, 4], &[6], &[5])), vec![3, 5, 4]);
    let mut f = frame(&c, &[3], &[6], &[5]);
    f.recent.origin = Origin::ProviderResponse;
    assert_eq!(ids(f), vec![6, 5]);
    let mut f = frame(&c, &[3], &[6], &[5]);
    f.taste.origin = Origin::Unknown;
    f.recent_seed = None;
    assert_eq!(ids(f), vec![5]);
}
#[test]
fn deny_alias_remove_conflict_no_cross_variant_availability() {
    let mut c: Vec<_> = (1..=12).map(row).collect();
    for (a, b) in [(2, 3), (4, 5), (6, 7)] {
        c[a].trusted_recording = Some(a as u32);
        c[b].trusted_recording = Some(a as u32);
        c[b].artist = c[a].artist;
    }
    c[3].policy = Policy::Blocked;
    c[5].artist = 123;
    c[6].availability = Availability::Unavailable;
    // Exact alias 8 may stand for unavailable media 7 *only* because 8 is independently confirmed available.
    let f = frame(&c, &[3, 5, 7, 8, 9], &[], &[]);
    assert_eq!(ids(f), vec![8, 9]);
}
#[test]
fn whole_snapshot_ambiguous_or_forbidden_fails_closed() {
    let c = [row(1), row(2), row(3)];
    let mut f = frame(&c, &[3], &[], &[]);
    f.local_consent = false;
    assert_eq!(compose(f), Err(Reject::NoConsent));
    let mut f = frame(&c, &[3], &[], &[]);
    f.catalog_origin = Origin::ProviderResponse;
    assert_eq!(compose(f), Err(Reject::NoCatalogPermission));
    let bad = [row(1), row(1)];
    assert_eq!(
        compose(frame(&bad, &[], &[], &[])),
        Err(Reject::AmbiguousCatalog)
    );
    let mut invalid = row(1);
    invalid.trusted_recording = Some(0);
    assert_eq!(
        compose(frame(&[invalid], &[], &[], &[])),
        Err(Reject::AmbiguousCatalog)
    );
    assert_eq!(
        compose(frame(&[row(0)], &[], &[], &[])),
        Err(Reject::AmbiguousCatalog)
    );
    let mut f = frame(&c, &[3], &[], &[]);
    f.limit = 0;
    assert_eq!(compose(f), Err(Reject::InvalidBound));
    let mut f = frame(&c, &[3], &[], &[]);
    f.limit = 21;
    assert_eq!(compose(f), Err(Reject::InvalidBound));
    let too_many = [3; LANE_MAX + 1];
    assert_eq!(
        compose(frame(&c, &too_many, &[], &[])),
        Err(Reject::InvalidBound)
    );
    let over_catalog = vec![row(2); CATALOG_MAX + 1];
    assert_eq!(
        compose(frame(&over_catalog, &[], &[], &[])),
        Err(Reject::InvalidBound)
    );
    let mut f = frame(&c, &too_many, &[], &[]);
    f.recent.origin = Origin::ProviderResponse;
    assert!(compose(f).unwrap().is_empty()); // denied lanes are never inspected.
}

#[test]
fn soft_quotas_keep_strict_prefix_then_use_remaining_unheard_in_rotation() {
    let c: Vec<_> = (1..=24).map(row).collect();
    let lib: Vec<_> = (10..=20).collect();
    let soft = |f: Inputs<'_>| {
        compose_soft(f)
            .unwrap()
            .into_iter()
            .map(|p| p.media)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        soft(frame(&c, &[], &[], &lib)),
        (10..20).collect::<Vec<_>>()
    );
    let mut small = frame(&c, &[], &[], &lib);
    small.limit = 1;
    assert_eq!(soft(small), vec![10]);
    let (r, t) = ([4, 3], [5]);
    let base = frame(&c, &r, &t, &lib);
    assert_eq!(ids(base), vec![4, 5, 10, 3, 11, 12]);
    assert_eq!(
        soft(frame(&c, &r, &t, &lib)),
        vec![4, 5, 10, 3, 11, 12, 13, 14, 15, 16]
    );
    let r = [3, 4, 5, 6, 7, 8, 9];
    let t = [10, 11, 12, 13, 14, 15, 16];
    assert_eq!(
        soft(frame(&c, &r, &t, &[])),
        vec![3, 10, 4, 11, 5, 12, 6, 7, 13, 8]
    );
}
#[test]
fn soft_never_fills_from_replay_artist_saturation_or_unpermitted_lane() {
    let mut c: Vec<_> = (1..=10).map(row).collect();
    c[2].hearing = Hearing::Heard;
    c[3].policy = Policy::Blocked;
    c[4].availability = Availability::Unknown;
    for x in &mut c[5..9] {
        x.artist = 6;
    }
    let mut f = frame(&c, &[], &[10], &[3, 4, 5, 6, 7, 8, 9, 6, 7]);
    f.taste.origin = Origin::ProviderResponse;
    assert_eq!(
        compose_soft(f).unwrap(),
        vec![
            Pick {
                media: 6,
                source: Source::Library
            },
            Pick {
                media: 7,
                source: Source::Library
            }
        ]
    );
}
