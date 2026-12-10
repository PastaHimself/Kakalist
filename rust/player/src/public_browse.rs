//! Fixed public browse roots only. Unsupported navigation, pagination and renderers fall back
//! as a whole; the bridge never copies a visitor/session, a private library, or an HTTP reply.
use crate::search_transport::{public_fields, request, write_result, Fetch};
use serde_json::{json, Value};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
const ENDPOINT: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid public browse input")
}
fn read(input: impl Read, cap: usize) -> io::Result<Value> {
    let mut b = vec![];
    input.take(cap as u64 + 1).read_to_end(&mut b)?;
    if b.len() > cap {
        return Err(invalid());
    }
    serde_json::from_slice(&b).map_err(|_| invalid())
}
fn body(v: &Value) -> io::Result<Value> {
    let obj = v
        .as_object()
        .filter(|m| m.len() == 5 && m.get("v").and_then(Value::as_u64) == Some(1))
        .ok_or_else(invalid)?;
    let s = |k: &str| obj.get(k).and_then(Value::as_str).ok_or_else(invalid);
    let id = s("id")?;
    if !matches!(id, "FEmusic_charts" | "FEmusic_new_releases") {
        return Err(invalid());
    }
    let ctx = request(s("version")?, "fixed", s("hl")?, s("gl")?)?;
    Ok(json!({"context":ctx["context"],"browseId":id}))
}
// Preserve order and duplicates. In particular don't strip a pagination/country selector or
// an opaque, parameterised navigation endpoint and then return a misleading 'complete' page.
fn unknown_nav(v: &Value) -> bool {
    match v {
        Value::Object(o) => o.iter().any(|(k, v)| {
            matches!(
                k.as_str(),
                "continuations"
                    | "continuationItemRenderer"
                    | "chipCloudRenderer"
                    | "musicMultiSelectMenuRenderer"
            ) || k == "browseEndpoint" && v.get("params").is_some()
                || unknown_nav(v)
        }),
        Value::Array(a) => a.iter().any(unknown_nav),
        _ => false,
    }
}
fn shelf(v: &Value) -> Option<Value> {
    let obj = v.as_object()?;
    let (ty, x) = obj.iter().find(|(k, _)| {
        matches!(
            k.as_str(),
            "musicShelfRenderer"
                | "musicPlaylistShelfRenderer"
                | "musicCarouselShelfRenderer"
                | "gridRenderer"
        )
    })?;
    let (arr, rows) = ["contents", "items"]
        .iter()
        .find_map(|k| x.get(k)?.as_array().map(|a| (*k, a)))?;
    if rows.len() > 5000 || unknown_nav(x) {
        return None;
    }
    let mut clean = serde_json::Map::new();
    for k in ["title", "subtitle", "navigationEndpoint"] {
        if let Some(v) = x.get(k) {
            clean.insert(k.into(), public_fields(v));
        }
    }
    if let Some(h) = x.get("header") {
        let (key, inner) = h.as_object()?.iter().find(|(k, _)| {
            matches!(
                k.as_str(),
                "musicCarouselShelfBasicHeaderRenderer" | "gridHeaderRenderer"
            )
        })?;
        let mut fields = serde_json::Map::new();
        for k in ["title", "strapline", "thumbnail", "navigationEndpoint"] {
            if let Some(a) = inner.get(k) {
                fields.insert(k.to_string(), public_fields(a));
            }
        }
        if inner.get("moreContentButton").is_some() {
            return None;
        }
        clean.insert("header".into(), json!({key:fields}));
    }
    let mut out = Vec::new();
    for row in rows {
        let (rk, rv) = row.as_object()?.iter().find(|(k, _)| {
            matches!(
                k.as_str(),
                "musicResponsiveListItemRenderer" | "musicTwoRowItemRenderer"
            )
        })?;
        if rv.get("title").is_none() && rv.get("flexColumns").is_none() {
            return None;
        }
        out.push(json!({rk:public_fields(rv)}))
    }
    clean.insert(arr.into(), Value::Array(out));
    Some(json!({ty:clean}))
}
pub fn response(input: impl Read) -> io::Result<Fetch> {
    let v = read(input, 16 * 1024 * 1024)?;
    let project = || -> Option<Value> {
        if v.get("error").is_some() {
            return None;
        }
        let contents = v.get("contents")?;
        let sections = if let Some(c) = contents.get("sectionListRenderer") {
            c
        } else {
            let tabs = contents
                .pointer("/singleColumnBrowseResultsRenderer/tabs")?
                .as_array()?;
            if tabs.len() != 1 {
                return None;
            }
            tabs[0].pointer("/tabRenderer/content/sectionListRenderer")?
        };
        if sections.get("header").is_some() || sections.get("continuations").is_some() {
            return None;
        }
        let raw = sections.get("contents")?.as_array()?;
        if raw.is_empty() || raw.len() > 1000 {
            return None;
        }
        let shelves = raw.iter().map(shelf).collect::<Option<Vec<_>>>()?;
        let mut out = json!({"contents":{"sectionListRenderer":{"contents":shelves}}});
        if let Some(h) = v.get("header") {
            let (k, x) = h.as_object()?.iter().find(|(k, _)| {
                matches!(
                    k.as_str(),
                    "musicHeaderRenderer" | "musicVisualHeaderRenderer"
                )
            })?;
            out["header"] = json!({k:{"title":public_fields(x.get("title")?)}});
        }
        if let Some(t) = v
            .pointer("/microformat/microformatDataRenderer/title")
            .and_then(Value::as_str)
        {
            out["microformat"] = json!({"microformatDataRenderer":{"title":t}});
        }
        Some(out)
    };
    match project() {
        Some(v) => Ok(Fetch::Data(serde_json::to_vec(&v).map_err(|_| invalid())?)),
        None => Ok(Fetch::Unavailable),
    }
}
pub fn bridge_with(
    input: impl Read,
    out: impl Write,
    fetch: impl FnOnce(Value) -> io::Result<Fetch>,
) -> io::Result<()> {
    write_result(fetch(body(&read(input, 1024)?)?)?, out)
}
pub fn bridge(input: impl Read, out: impl Write) -> io::Result<()> {
    bridge_with(input, out, |body| {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(12))
            .redirects(0)
            .user_agent("Kakalist public browse")
            .build();
        match agent
            .post(ENDPOINT)
            .set("Content-Type", "application/json")
            .send_string(&body.to_string())
        {
            Ok(r) if r.status() == 200 => response(r.into_reader()),
            Err(ureq::Error::Status(code, _)) if matches!(code, 401 | 403 | 429) => {
                Ok(Fetch::Refused(code))
            }
            _ => Ok(Fetch::Unavailable),
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_two_fixed_public_roots() {
        for id in [
            "FEmusic_charts",
            "FEmusic_new_releases",
            "FEmusic_home",
            "FEmusic_library",
            "VLSE",
            "https://example.org",
        ] {
            let q = json!({"v":1,"id":id,"version":"1.2","hl":"en","gl":"GB"});
            assert_eq!(
                body(&q).is_ok(),
                matches!(id, "FEmusic_charts" | "FEmusic_new_releases")
            );
            let mut bad = q;
            bad["visitorData"] = json!("x");
            assert!(body(&bad).is_err());
        }
    }
    #[test]
    fn complete_known_shelves_or_no_native_page() {
        let row = json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"Test"}]},"menu":{"feedbackToken":"SECRET"}}});
        let mut p = json!({"responseContext":{"visitorData":"SECRET"},"contents":{"sectionListRenderer":{"contents":[{"gridRenderer":{"items":[row.clone(),row]}}]}}});
        let project = |p: &Value| response(p.to_string().as_bytes()).unwrap();
        let Fetch::Data(out) = project(&p) else {
            panic!()
        };
        let s = String::from_utf8(out).unwrap();
        assert!(!s.contains("SECRET"));
        assert_eq!(s.matches("Test").count(), 2);
        p["contents"]["sectionListRenderer"]["contents"][0]["gridRenderer"]["items"][1] =
            json!({"unknownRenderer":{}});
        assert_eq!(project(&p), Fetch::Unavailable);
        p["contents"]["sectionListRenderer"]["contents"][0]["gridRenderer"]["items"][1] =
            json!({"continuationItemRenderer":{"token":"not for a different session"}});
        assert_eq!(project(&p), Fetch::Unavailable);
    }
}
