//! Credential-free first-page Songs search. Fixed endpoint, HTTPS, no cookies, redirects, database or account access.
use serde_json::{json, Value};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
const ENDPOINT: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const SONG_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const LIMIT: usize = 16 * 1024 * 1024;
const IN: &[u8; 8] = b"KKAQS1\r\n";
const OUT: &[u8; 8] = b"KKARS1\r\n";
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid anonymous search frame")
}
#[derive(Debug, PartialEq, Eq)]
pub enum Fetch {
    Data(Vec<u8>),
    Refused(u16),
    Unavailable,
}
pub(crate) fn request(version: &str, query: &str, hl: &str, gl: &str) -> io::Result<Value> {
    if !(1..=40).contains(&hl.len())
        || !hl.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || (!gl.is_empty() && gl.len() != 2)
        || !gl.bytes().all(|b| b.is_ascii_alphabetic())
        || version.is_empty()
        || version.len() > 64
        || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || query.trim().is_empty()
        || query.len() > 4096
        || query.contains('\0')
    {
        return Err(invalid());
    }
    let mut client = json!({"clientName":"WEB_REMIX","clientVersion":version,"hl":hl});
    if !gl.is_empty() {
        client["gl"] = json!(gl);
    }
    Ok(json!({"context":{"client":client},"query":query,"params":SONG_FILTER}))
}
fn payload(input: impl Read) -> io::Result<(String, String, String, String)> {
    let mut buf = vec![];
    input.take(4228).read_to_end(&mut buf)?;
    let mut p = buf.as_slice();
    fn take<'a>(p: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
        let (a, b) = p.split_at_checked(n).ok_or_else(invalid)?;
        *p = b;
        Ok(a)
    }
    fn string(p: &mut &[u8], cap: usize) -> io::Result<String> {
        let n = u32::from_be_bytes(take(p, 4)?.try_into().unwrap()) as usize;
        if n > cap {
            return Err(invalid());
        }
        String::from_utf8(take(p, n)?.to_vec()).map_err(|_| invalid())
    }
    if take(&mut p, 8)? != IN {
        return Err(invalid());
    }
    let v = string(&mut p, 64)?;
    let q = string(&mut p, 4096)?;
    let hl = string(&mut p, 40)?;
    let gl = string(&mut p, 2)?;
    if !p.is_empty() {
        return Err(invalid());
    }
    Ok((v, q, hl, gl))
}
// Rebuild only the display/playback shape for known public Songs shelves; never forward an HTTP reply.
pub(crate) fn public_fields(v: &Value) -> Value {
    match v {
        Value::Object(obj) => Value::Object(
            obj.iter()
                .filter_map(|(k, v)| {
                    let safe = matches!(
                        k.as_str(),
                        "musicResponsiveListItemRenderer"
                            | "musicItemRendererDisplayPolicy"
                            | "onTap"
                            | "thumbnailRenderer"
                            | "playlistItemData"
                            | "videoId"
                            | "flexColumns"
                            | "musicResponsiveListItemFlexColumnRenderer"
                            | "fixedColumns"
                            | "musicResponsiveListItemFixedColumnRenderer"
                            | "text"
                            | "runs"
                            | "simpleText"
                            | "navigationEndpoint"
                            | "watchEndpoint"
                            | "browseEndpoint"
                            | "browseId"
                            | "browseEndpointContextSupportedConfigs"
                            | "browseEndpointContextMusicConfig"
                            | "pageType"
                            | "watchEndpointMusicSupportedConfigs"
                            | "watchEndpointMusicConfig"
                            | "musicVideoType"
                            | "thumbnail"
                            | "musicThumbnailRenderer"
                            | "thumbnails"
                            | "width"
                            | "height"
                            | "badges"
                            | "musicInlineBadgeRenderer"
                            | "icon"
                            | "iconType"
                            | "accessibility"
                            | "accessibilityData"
                            | "label"
                            | "overlay"
                            | "musicItemThumbnailOverlayRenderer"
                            | "content"
                            | "musicPlayButtonRenderer"
                            | "playNavigationEndpoint"
                            | "subtitle"
                            | "title"
                    );
                    if k == "url" {
                        let u = v.as_str()?.split(['?', '#']).next()?;
                        if [
                            "https://i.ytimg.com/",
                            "https://lh3.googleusercontent.com/",
                            "https://yt3.ggpht.com/",
                            "https://yt3.googleusercontent.com/",
                        ]
                        .iter()
                        .any(|host| u.starts_with(host))
                        {
                            return Some((k.clone(), Value::String(u.to_owned())));
                        }
                    }
                    safe.then(|| (k.clone(), public_fields(v)))
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(public_fields).collect()),
        other => other.clone(),
    }
}
fn project(v: &Value) -> Option<Value> {
    let sections=v.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(||v.pointer("/contents/sectionListRenderer/contents"))?.as_array()?;
    let mut shelves = Vec::new();
    for section in sections {
        if let Some(shelf) = section.get("musicShelfRenderer") {
            shelves.push(shelf);
        } else if let Some(nested) = section.get("itemSectionRenderer") {
            // When a shelf exists, the original filtered search only reads nested shelf renderers.
            // It ignores non-result announcements/empty sections; unsupported playable shelf types fall back.
            if let Some(items) = nested.get("contents") {
                for item in items.as_array()? {
                    if item.get("musicPlaylistShelfRenderer").is_some()
                        || item.get("musicCarouselShelfRenderer").is_some()
                    {
                        return None;
                    }
                    if let Some(shelf) = item.get("musicShelfRenderer") {
                        shelves.push(shelf);
                    }
                }
            }
        } else {
            return None;
        }
    }
    if !sections.is_empty() && shelves.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for shelf in shelves {
        let rows = shelf.get("contents")?.as_array()?;
        let mut clean = Vec::new();
        for row in rows {
            let item = row.get("musicResponsiveListItemRenderer")?;
            if !item.get("flexColumns")?.is_array() {
                return None;
            }
            let public = public_fields(row);
            clean.push(public);
        }
        let mut result = json!({"contents":clean});
        if let Some(continuations) = shelf.get("continuations") {
            let array = continuations.as_array()?;
            if !array.is_empty() {
                let cursor = array
                    .first()?
                    .pointer("/nextContinuationData/continuation")?
                    .as_str()?;
                if !cursor_ok(cursor) || array.len() != 1 {
                    return None;
                }
                result["continuations"] = json!([{"nextContinuationData":{"continuation":cursor}}]);
            }
        }
        out.push(json!({"musicShelfRenderer":result}));
    }
    Some(json!({"contents":{"sectionListRenderer":{"contents":out}}}))
}
pub fn response(input: impl Read) -> io::Result<Fetch> {
    let mut buf = vec![];
    input.take(LIMIT as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > LIMIT {
        return Err(invalid());
    }
    let v: Value = serde_json::from_slice(&buf).map_err(|_| invalid())?;
    if v.get("error").is_some() || !v.get("contents").is_some_and(Value::is_object) {
        return Err(invalid());
    }
    match project(&v) {
        Some(p) => Ok(Fetch::Data(serde_json::to_vec(&p).map_err(|_| invalid())?)),
        None => Ok(Fetch::Unavailable),
    }
}
pub fn fetch(version: &str, query: &str, hl: &str, gl: &str) -> io::Result<Fetch> {
    let body = request(version, query, hl, gl)?;
    http(body, None)
}
/// Continue a public Songs result. Opaque cursor only; never send the search query again.
pub fn continue_songs(version: &str, cursor: &str, hl: &str, gl: &str) -> io::Result<Fetch> {
    if !cursor_ok(cursor) {
        return Err(invalid());
    }
    let mut body = request(version, "unused", hl, gl)?;
    let obj = body.as_object_mut().ok_or_else(invalid)?;
    obj.remove("query");
    obj.remove("params");
    http(body, Some(cursor))
}
fn http(body: Value, cursor: Option<&str>) -> io::Result<Fetch> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .redirects(0)
        .user_agent("Kakalist anonymous search")
        .build();
    let mut req = agent.post(ENDPOINT);
    if let Some(c) = cursor {
        req = req.query("continuation", c).query("ctoken", c);
    }
    match req
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
    {
        Ok(r) if r.status() == 200 => {
            if cursor.is_some() {
                next_response(r.into_reader())
            } else {
                response(r.into_reader())
            }
        }
        Err(ureq::Error::Status(code, _)) if matches!(code, 401 | 403 | 429) => {
            Ok(Fetch::Refused(code))
        }
        _ => Ok(Fetch::Unavailable),
    }
}
pub fn bridge(input: impl Read, mut out: impl Write) -> io::Result<()> {
    let (version, query, hl, gl) = payload(input)?;
    let result = fetch(&version, &query, &hl, &gl)?;
    write_result(result, &mut out)
}
pub(crate) fn write_result(result: Fetch, mut out: impl Write) -> io::Result<()> {
    out.write_all(OUT)?;
    match result {
        Fetch::Data(data) => {
            out.write_all(&[0])?;
            out.write_all(&(data.len() as u32).to_be_bytes())?;
            out.write_all(&data)?;
        }
        Fetch::Refused(code) => {
            out.write_all(&[1])?;
            out.write_all(&u32::from(code).to_be_bytes())?;
        }
        Fetch::Unavailable => {
            out.write_all(&[2])?;
            out.write_all(&0u32.to_be_bytes())?;
        }
    }
    out.flush()
}
// V2 remains a fixed endpoint: nine explicit app filters only, anonymous context only.
fn filter_value(filter: &str) -> Option<&'static str> {
    Some(match filter {
        "SONG" => SONG_FILTER,
        "VIDEO" => "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D",
        "ALBUM" => "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D",
        "ARTIST" => "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D",
        "FEATURED_PLAYLIST" => "EgeKAQQoADgBagwQDhAKEAMQBRAJEAQ%3D",
        "COMMUNITY_PLAYLIST" => "EgeKAQQoAEABagoQAxAEEAoQCRAF",
        "PODCAST" => "EgWKAQJQAWoKEAkQChAFEAMQBA%3D%3D",
        "EPISODE" => "EgWKAQJIAWoKEAkQChAFEAMQBA%3D%3D",
        "PROFILE" => "EgWKAQJYAWoSEAUQCRADEAQQEBAVEAoQDhAR",
        _ => return None,
    })
}
fn cursor_ok(c: &str) -> bool {
    !c.is_empty() && c.len() <= 32768 && c.bytes().all(|b| b.is_ascii_graphic())
}
fn projected_continuation(v: &Value) -> Option<Value> {
    let s = v.pointer("/continuationContents/musicShelfContinuation")?;
    let mut rows = vec![];
    let mut cursor = None;
    let key = s.pointer("/continuations/0/nextContinuationData/continuation");
    if let Some(v) = key {
        let c = v.as_str()?;
        if !cursor_ok(c) {
            return None;
        }
        cursor = Some(c.to_owned());
    }
    for row in s.get("contents")?.as_array()? {
        if let Some(r) = row.get("continuationItemRenderer") {
            let c = r
                .pointer("/continuationEndpoint/continuationCommand/token")?
                .as_str()?;
            if !cursor_ok(c) || cursor.as_deref().is_some_and(|v| v != c) {
                return None;
            }
            cursor = Some(c.to_owned());
            continue;
        }
        if !row
            .pointer("/musicResponsiveListItemRenderer/flexColumns")?
            .is_array()
        {
            return None;
        }
        rows.push(public_fields(row));
    }
    if s.get("continuations").is_some_and(|v| {
        v.as_array()
            .is_none_or(|a| a.len() > 1 || (!a.is_empty() && key.is_none()))
    }) {
        return None;
    }
    let mut shelf = json!({"contents":rows});
    if let Some(c) = cursor {
        shelf["continuations"] = json!([{"nextContinuationData":{"continuation":c}}]);
    }
    Some(json!({"continuationContents":{"musicShelfContinuation":shelf}}))
}
pub fn next_response(input: impl Read) -> io::Result<Fetch> {
    let mut buf = vec![];
    input.take(LIMIT as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > LIMIT {
        return Err(invalid());
    }
    let v: Value = serde_json::from_slice(&buf).map_err(|_| invalid())?;
    if v.get("error").is_some() {
        return Err(invalid());
    }
    match projected_continuation(&v) {
        Some(p) => Ok(Fetch::Data(serde_json::to_vec(&p).map_err(|_| invalid())?)),
        None => Ok(Fetch::Unavailable),
    }
}
pub fn bridge_v2(input: impl Read, out: impl Write) -> io::Result<()> {
    bridge_v2_with(input, out, http)
}
/// Injection is code-only for offline deterministic clients/tests. Production has no configurable origin.
pub fn bridge_v2_with(
    input: impl Read,
    out: impl Write,
    fetch: impl FnOnce(Value, Option<&str>) -> io::Result<Fetch>,
) -> io::Result<()> {
    let mut b = vec![];
    input.take(95_001).read_to_end(&mut b)?;
    if b.len() > 95_000 {
        return Err(invalid());
    }
    let v: Value = serde_json::from_slice(&b).map_err(|_| invalid())?;
    let obj = v.as_object().filter(|m| m.len() == 7).ok_or_else(invalid)?;
    if obj.get("v").and_then(Value::as_u64) != Some(2) {
        return Err(invalid());
    }
    let s = |key: &str| obj.get(key).and_then(Value::as_str).ok_or_else(invalid);
    let mut body = request(s("version")?, s("query")?, s("hl")?, s("gl")?)?;
    let filter = filter_value(s("filter")?).ok_or_else(invalid)?;
    let raw = s("cursor")?;
    let cursor = if raw.is_empty() {
        body["params"] = json!(filter);
        None
    } else {
        if !cursor_ok(raw) {
            return Err(invalid());
        }
        body.as_object_mut().unwrap().remove("params");
        body.as_object_mut().unwrap().remove("query");
        Some(raw)
    };
    write_result(fetch(body, cursor)?, out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_filters_match_the_pinned_app_and_continuation_is_scoped() {
        let model = include_str!(
            "../../../shared/src/commonMain/kotlin/com/metrolist/shared/model/Models.kt"
        );
        for filter in [
            "SONG",
            "VIDEO",
            "ALBUM",
            "ARTIST",
            "FEATURED_PLAYLIST",
            "COMMUNITY_PLAYLIST",
            "PODCAST",
            "EPISODE",
            "PROFILE",
        ] {
            let expected = filter_value(filter).unwrap();
            assert!(model.contains(&format!("{filter}(\"{expected}\"")));
            for cursor in ["", "synthetic+/%"] {
                let req = json!({"v":2,"version":"1.0","query":"fixture","hl":"en","gl":"US","filter":filter,"cursor":cursor});
                bridge_v2_with(req.to_string().as_bytes(), Vec::new(), |body, c| {
                    assert!(body.get("context").is_some());
                    if cursor.is_empty() {
                        assert_eq!(c, None);
                        assert_eq!(body["params"], expected)
                    } else {
                        assert_eq!(c, Some(cursor));
                        assert_eq!(body.as_object().unwrap().len(), 1)
                    }
                    Ok(Fetch::Unavailable)
                })
                .unwrap();
            }
        }
        let page = json!({"continuationContents":{"musicShelfContinuation":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[],"musicItemRendererDisplayPolicy":"GREY","trackingParams":"SECRET"}},{"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"next"},"clickTrackingParams":"SECRET"}}}]}}});
        let p = projected_continuation(&page).unwrap().to_string();
        assert!(p.contains("next") && p.contains("GREY") && !p.contains("SECRET"));
        for bad in [
            json!({"unknown":{}}),
            json!({"continuationContents":{"musicShelfContinuation":{"contents":[{"unknownRenderer":{}}]}}}),
        ] {
            assert!(projected_continuation(&bad).is_none());
        }
    }
    #[test]
    fn fixed_public_request_does_not_accept_credentials_or_arbitrary_origin() {
        let r = request("1.20261201.00.00", "Beethoven", "en", "US").unwrap();
        assert_eq!(r["context"]["client"]["clientName"], "WEB_REMIX");
        assert_eq!(r["params"], SONG_FILTER);
        assert!(
            request("1.0", "test", "en", "").unwrap()["context"]["client"]
                .get("gl")
                .is_none()
        );
        assert!(request("1.0", "test", "en", "X").is_err());
        assert_eq!(r.as_object().unwrap().len(), 3);
        assert!(request("https://other.host", "x", "en", "US").is_err());
        assert!(request("1.0", " ", "en", "US").is_err());
        assert!(request("1.0", &"a".repeat(4097), "en", "US").is_err());
    }
    #[test]
    fn invalid_or_trailing_input_is_rejected_before_network() {
        assert!(payload(b"KKQQQQQQ".as_slice()).is_err());
        let mut input = IN.to_vec();
        for f in ["1.0", "test", "fi", "FI"] {
            input.extend_from_slice(&(f.len() as u32).to_be_bytes());
            input.extend_from_slice(f.as_bytes());
        }
        assert_eq!(
            payload(input.as_slice()).unwrap(),
            (
                "1.0".to_owned(),
                "test".to_owned(),
                "fi".to_owned(),
                "FI".to_owned()
            )
        );
        input.push(0);
        assert!(payload(input.as_slice()).is_err());
    }
    #[test]
    fn projection_drops_metadata_and_tokens_and_never_silently_drops_unknown_rows() {
        let r = json!({"responseContext":{"visitorData":"SECRET"},"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[],"trackingParams":"SECRET","menu":{"feedbackToken":"SECRET"},"playlistItemData":{"videoId":"aaaaaaaaaaa"}}}],"continuations":[{"nextContinuationData":{"continuation":"page-two","clickTrackingParams":"SECRET"}}]}}]}}});
        let p = project(&r).unwrap().to_string();
        assert!(p.contains("page-two") && p.contains("aaaaaaaaaaa"));
        assert!(!p.contains("SECRET"));
        assert_eq!(
            project(
                &json!({"contents":{"sectionListRenderer":{"contents":[{"unknownSection":{}}]}}})
            ),
            None
        );
    }
    #[test]
    fn only_valid_bounded_provider_pages_are_returned() {
        let data = br#"{"contents":{"sectionListRenderer":{"contents":[]}}}"#;
        assert_eq!(
            response(data.as_slice()).unwrap(),
            Fetch::Data(data.to_vec())
        );
        assert!(response(br#"{"error":{"message":"denied"}}"#.as_slice()).is_err());
        assert!(response(b"not json".as_slice()).is_err());
        assert!(response(io::repeat(b'a').take(LIMIT as u64 + 1)).is_err());
    }
}
