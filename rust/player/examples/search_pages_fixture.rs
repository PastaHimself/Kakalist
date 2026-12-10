//! Offline-only synthetic provider transport: same request validation and projection as production.
use kakalist_player::search_transport::{bridge_v2_with, next_response, response, Fetch};
use serde_json::{json, Value};
use std::io;
fn row(id: &str, label: &str) -> Value {
    json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":id},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":label}]}}}],"trackingParams":"DO_NOT_FORWARD","menu":{"feedbackToken":"DO_NOT_FORWARD"}}})
}
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("bridge-public-browse-v1") {
        return kakalist_player::public_browse::bridge_with(
            io::stdin().lock(),
            io::stdout().lock(),
            |body| {
                if body.get("params").is_some() || body.get("cursor").is_some() {
                    return Err(io::Error::other("unexpected browse context"));
                }
                let q = json!({"responseContext":{"visitorData":"DO_NOT_FORWARD"},"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"title":{"runs":[{"text":"Charts"}]},"contents":[row("aaaaaaaaaaa","First"),row("aaaaaaaaaaa","Duplicate"),row("bbbbbbbbbbb","Second")]}}]}}});
                kakalist_player::public_browse::response(q.to_string().as_bytes())
            },
        );
    }
    if std::env::args().nth(1).as_deref() != Some("bridge-anon-search-v2") {
        return Err(io::Error::other("incorrect protocol"));
    }
    bridge_v2_with(io::stdin().lock(), io::stdout().lock(), |body, cursor| {
        if cursor.is_none() {
            if body["query"] != "fixture" && body["query"] != "fixture-other" {
                return Ok(Fetch::Unavailable);
            }
            if body.get("params").is_none() {
                return Err(io::Error::other("missing app filter"));
            }
            let params = body["params"].as_str().unwrap();
            let browse = |id: &str, ty: &str| json!({"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Named result"}]}}}],"navigationEndpoint":{"browseEndpoint":{"browseId":id,"browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":ty}}}}}});
            let rows = match params {
                "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D" => {
                    vec![browse("MPREb_native", "MUSIC_PAGE_TYPE_ALBUM")]
                }
                "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D" => {
                    vec![browse("UC_native", "MUSIC_PAGE_TYPE_ARTIST")]
                }
                "EgeKAQQoADgBagwQDhAKEAMQBRAJEAQ%3D" | "EgeKAQQoAEABagoQAxAEEAoQCRAF" => {
                    vec![browse("VLPLfixture", "MUSIC_PAGE_TYPE_PLAYLIST")]
                }
                "EgWKAQJQAWoKEAkQChAFEAMQBA%3D%3D" => vec![browse(
                    "MPSP_fixture",
                    "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE",
                )],
                "EgWKAQJIAWoKEAkQChAFEAMQBA%3D%3D" => vec![browse(
                    "MPEDfixture",
                    "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE",
                )],
                "EgWKAQJYAWoSEAUQCRADEAQQEBAVEAoQDhAR" => {
                    vec![browse("PROFILE_fixture", "MUSIC_PAGE_TYPE_USER_CHANNEL")]
                }
                _ => vec![
                    row("aaaaaaaaaaa", "First"),
                    row("aaaaaaaaaaa", "Duplicate"),
                    row("bbbbbbbbbbb", "Second"),
                ],
            };
            let q = json!({"responseContext":{"visitorData":"DO_NOT_FORWARD"},"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":rows,"continuations":[{"nextContinuationData":{"continuation":"native-page-2"}}]}}]}}});
            response(q.to_string().as_bytes())
        } else {
            if body.get("query").is_some()
                || body.get("params").is_some()
                || cursor != Some("native-page-2")
            {
                return Err(io::Error::other("unowned or incorrect continuation"));
            }
            let q = json!({"continuationContents":{"musicShelfContinuation":{"contents":[row("bbbbbbbbbbb","Second"),row("ccccccccccc","Third"),{"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"native-page-2"},"clickTrackingParams":"DO_NOT_FORWARD"}}}]}}});
            next_response(q.to_string().as_bytes())
        }
    })
}
