//! Metadata-only first-page song search. Nothing contacts the fixed origin until consent + an explicit search.
use kakalist_player::search_transport::{self, Fetch};
use serde_json::Value;
use std::{
    collections::HashSet,
    io,
    sync::mpsc,
    time::{Duration, Instant},
};
type ResultPage = Result<Page, String>;
pub struct Song {
    pub title: String,
    pub artist: String,
    pub restricted: bool,
}
pub enum Page {
    Results(Vec<Song>, bool),
    Refused(u16),
    Unavailable,
}
fn text(v: &Value) -> Option<String> {
    let s = if let Some(raw) = v.get("simpleText").and_then(Value::as_str) {
        raw.to_owned()
    } else {
        let runs = v.get("runs")?.as_array()?;
        if runs.len() > 128 {
            return None;
        }
        let mut s = String::new();
        for r in runs {
            s.push_str(r.get("text")?.as_str()?);
            if s.len() > 2048 {
                return None;
            }
        }
        s
    };
    let s = s.trim();
    if s.is_empty() || s.len() > 2048 || s.chars().any(|c| c.is_control()) {
        None
    } else {
        Some(s.into())
    }
}
fn decode(f: Fetch) -> ResultPage {
    let bytes = match f {
        Fetch::Data(b) => b,
        Fetch::Refused(s) => return Ok(Page::Refused(s)),
        Fetch::Unavailable => return Ok(Page::Unavailable),
    };
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| "Unsupported public response.")?;
    let shelves = v
        .pointer("/contents/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or("Unsupported public result layout.")?;
    let mut out = vec![];
    let mut ids = HashSet::new();
    let mut more = false;
    for section in shelves {
        let shelf = section
            .get("musicShelfRenderer")
            .ok_or("Unsupported public shelf.")?;
        more |= shelf
            .get("continuations")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        for row in shelf
            .get("contents")
            .and_then(Value::as_array)
            .ok_or("Missing public result rows.")?
        {
            let r = row
                .get("musicResponsiveListItemRenderer")
                .ok_or("Unsupported result type.")?;
            let id = r
                .pointer("/playlistItemData/videoId")
                .or_else(|| r.pointer("/navigationEndpoint/watchEndpoint/videoId"))
                .and_then(Value::as_str)
                .ok_or("Result is not a song; no partial list shown.")?;
            if id.len() != 11
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err("Invalid public song identifier.".into());
            }
            if !ids.insert(id) {
                continue;
            }
            let title = r
                .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text")
                .and_then(text)
                .ok_or("Song title unavailable.")?;
            let artist = r
                .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text")
                .and_then(text)
                .unwrap_or_default();
            let restricted = r
                .get("musicItemRendererDisplayPolicy")
                .and_then(Value::as_str)
                .is_some_and(|s| s.contains("GREY_OUT"));
            if out.len() >= 100 {
                more = true;
                break;
            }
            out.push(Song {
                title,
                artist,
                restricted,
            });
        }
    }
    Ok(Page::Results(out, more))
}
fn live(q: &str) -> io::Result<Fetch> {
    // Version pinned by original docs/test-fixtures.md; no session, visitor, query log or fallback endpoint.
    search_transport::fetch("1.20260707.12.00", q, "en", "")
}
type Backend = fn(&str) -> io::Result<Fetch>;
pub struct Discovery {
    pub query: String,
    pub consent: bool,
    pub rows: Vec<Song>,
    pub message: String,
    backend: Backend,
    active: bool,
    generation: u64,
    rx: Option<(u64, mpsc::Receiver<ResultPage>)>,
    retry_after: Option<Instant>,
}
impl Discovery {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            consent: false,
            rows: vec![],
            message: "Offline until you enable and submit a search.".into(),
            backend: live,
            active: false,
            generation: 0,
            rx: None,
            retry_after: None,
        }
    }
    pub fn enter(&mut self) {
        self.clear();
        self.active = true;
    }
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.active = false;
        self.query.clear();
        self.consent = false;
        self.rows.clear();
        self.message = "Offline until you enable and submit a search.".into();
    }
    pub fn submit(&mut self) -> Result<(), String> {
        if !self.active || !self.consent {
            return Err("Enable anonymous search before sending a query.".into());
        }
        if self.rx.is_some() {
            return Err("A request is still finishing.".into());
        }
        if self.retry_after.is_some_and(|t| t > Instant::now()) {
            return Err("Provider rate limit; please wait before searching again.".into());
        }
        let q = self.query.trim();
        if q.is_empty() || q.chars().count() > 256 || q.chars().any(char::is_control) {
            return Err("Enter a search of 1–256 characters.".into());
        }
        self.rows.clear();
        let q = q.to_owned();
        let fetch = self.backend;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("explicit-public-search".into())
            .spawn(move || {
                let page = fetch(&q)
                    .map_err(|_| {
                        "Provider or connection unavailable; no stream was requested.".to_string()
                    })
                    .and_then(decode);
                let _ = tx.send(page);
            })
            .map_err(|_| "Cannot start search worker.")?;
        self.rx = Some((self.generation, rx));
        self.message = "Searching anonymously…".into();
        Ok(())
    }
    pub fn poll(&mut self) {
        let Some((g, rx)) = &self.rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(p) => p,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Search stopped unexpectedly.".into()),
        };
        let stale = *g != self.generation || !self.active || !self.consent;
        self.rx = None;
        if matches!(result, Ok(Page::Refused(429))) {
            self.retry_after = Some(Instant::now() + Duration::from_secs(60));
        }
        if stale {
            return;
        }
        self.rows.clear();
        self.message = match result {
            Ok(Page::Results(rows, more)) => {
                self.rows = rows;
                format!(
                    "{} public song results; metadata only.{}",
                    self.rows.len(),
                    if more { " First page only." } else { "" }
                )
            }
            Ok(Page::Refused(s)) => format!("Provider declined ({s}); no retries or playback."),
            Ok(Page::Unavailable) => {
                "Provider unavailable or unsupported; no results shown.".into()
            }
            Err(e) => e,
        };
    }
    #[cfg(feature = "fixture-search")]
    pub fn use_fixture(&mut self) {
        self.backend = fixture;
    }
}
#[cfg(any(test, feature = "fixture-search"))]
fn fixture(q: &str) -> io::Result<Fetch> {
    use serde_json::json;
    match q {
        "refused" => return Ok(Fetch::Refused(429)),
        "unavailable" => return Ok(Fetch::Unavailable),
        _ => (),
    }
    let row = |id: &str, t: &str, restricted: bool| json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":id},"musicItemRendererDisplayPolicy":if restricted{"MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT"}else{"NORMAL"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":t}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Fixture artist"}]}}}],"menu":{"secret":"DO_NOT_FORWARD"}}});
    let r = json!({"responseContext":{"visitorData":"DO_NOT_FORWARD"},"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[row("aaaaaaaaaaa","Synthetic song",false),row("aaaaaaaaaaa","Duplicate",false),row("bbbbbbbbbbb","Restricted song",true)],"continuations":[{"nextContinuationData":{"continuation":"private_fixture_cursor"}}]}}]}}});
    search_transport::response(r.to_string().as_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    #[test]
    fn consent_request_clear_and_rate_limit() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        fn f(q: &str) -> io::Result<Fetch> {
            CALLS.fetch_add(1, Ordering::SeqCst);
            fixture(q)
        }
        let mut d = Discovery::new();
        d.backend = f;
        d.enter();
        d.query = "test".into();
        assert!(d.submit().is_err());
        assert_eq!(CALLS.load(Ordering::SeqCst), 0);
        d.consent = true;
        d.submit().unwrap();
        while d.rx.is_some() {
            d.poll();
            std::thread::yield_now();
        }
        assert_eq!(d.rows.len(), 2);
        assert_eq!(d.rows[0].title, "Synthetic song");
        assert!(d.rows[1].restricted);
        assert!(d.message.contains("First page"));
        d.query = "refused".into();
        d.submit().unwrap();
        d.clear();
        while d.rx.is_some() {
            d.poll();
            std::thread::yield_now();
        }
        d.enter();
        d.consent = true;
        d.query = "no retry".into();
        assert!(d.submit().is_err());
        assert!(d.rows.is_empty());
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
    }
}
