//! Metadata-only paged song search. Nothing contacts the fixed origin until consent + an explicit search.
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
    id: String,
    pub title: String,
    pub artist: String,
    pub restricted: bool,
}
pub enum Page {
    Results(Vec<Song>, Option<String>, bool),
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
fn decode(f: Fetch, next: bool) -> ResultPage {
    let bytes = match f {
        Fetch::Data(b) => b,
        Fetch::Refused(s) => return Ok(Page::Refused(s)),
        Fetch::Unavailable => return Ok(Page::Unavailable),
    };
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| "Unsupported public response.")?;
    let shelves: Vec<&Value> = if next {
        vec![v
            .pointer("/continuationContents/musicShelfContinuation")
            .ok_or("Unsupported continuation layout.")?]
    } else {
        v.pointer("/contents/sectionListRenderer/contents")
            .and_then(Value::as_array)
            .ok_or("Unsupported public result layout.")?
            .iter()
            .map(|x| {
                x.get("musicShelfRenderer")
                    .ok_or("Unsupported public shelf.")
            })
            .collect::<Result<_, _>>()?
    };
    let mut out = vec![];
    let mut ids = HashSet::new();
    let mut cursor = None;
    let mut truncated = false;
    for shelf in shelves {
        if let Some(a) = shelf.get("continuations").and_then(Value::as_array) {
            if a.len() != 1 || cursor.is_some() {
                return Err("Ambiguous continuation; no page accepted.".into());
            }
            let c = a[0]
                .pointer("/nextContinuationData/continuation")
                .and_then(Value::as_str)
                .filter(|c| {
                    !c.is_empty() && c.len() <= 32768 && c.bytes().all(|b| b.is_ascii_graphic())
                })
                .ok_or("Invalid continuation.")?;
            cursor = Some(c.to_owned());
        }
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
                truncated = true;
                break;
            }
            out.push(Song {
                id: id.to_owned(),
                title,
                artist,
                restricted,
            });
        }
    }
    Ok(Page::Results(out, cursor, truncated))
}
fn live(q: &str, cursor: Option<&str>) -> io::Result<Fetch> {
    // Version pinned by original docs/test-fixtures.md; no session, visitor, query log or fallback endpoint.
    if let Some(c) = cursor {
        return search_transport::continue_songs("1.20260707.12.00", c, "en", "");
    }
    search_transport::fetch("1.20260707.12.00", q, "en", "")
}
type Backend = fn(&str, Option<&str>) -> io::Result<Fetch>;
pub struct Discovery {
    pub query: String,
    pub consent: bool,
    pub rows: Vec<Song>,
    pub message: String,
    backend: Backend,
    submitted: String,
    cursor: Option<String>,
    used: HashSet<String>,
    pages: usize,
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
            submitted: String::new(),
            cursor: None,
            used: HashSet::new(),
            pages: 0,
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
        self.submitted.clear();
        self.cursor = None;
        self.used.clear();
        self.pages = 0;
        self.consent = false;
        self.rows.clear();
        self.message = "Offline until you enable and submit a search.".into();
    }
    pub fn submit(&mut self) -> Result<(), String> {
        self.start(false)
    }
    pub fn more(&mut self) -> Result<(), String> {
        self.start(true)
    }
    pub fn has_more(&self) -> bool {
        self.cursor.is_some() && self.rx.is_none() && self.query.trim() == self.submitted
    }
    fn start(&mut self, next: bool) -> Result<(), String> {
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
        let q = q.to_owned();
        let cursor = if next {
            if q != self.submitted || self.pages >= 8 {
                return Err("Start a new search before loading another page.".into());
            }
            let c = self.cursor.take().ok_or("No next page available.")?;
            self.used.insert(c.clone());
            Some(c)
        } else {
            self.rows.clear();
            self.used.clear();
            self.pages = 0;
            self.cursor = None;
            self.submitted.clone_from(&q);
            None
        };
        let fetch = self.backend;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("explicit-public-search".into())
            .spawn(move || {
                let page = fetch(&q, cursor.as_deref())
                    .map_err(|_| {
                        "Provider or connection unavailable; no stream was requested.".to_string()
                    })
                    .and_then(|f| decode(f, next));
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
        if self.query.trim() != self.submitted {
            self.cursor = None;
            self.message = "Query changed; submit to search.".into();
            return;
        }
        self.message = match result {
            Ok(Page::Results(rows, cursor, truncated)) => {
                let mut ids: HashSet<String> = self.rows.iter().map(|r| r.id.clone()).collect();
                self.rows
                    .extend(rows.into_iter().filter(|r| ids.insert(r.id.clone())));
                self.pages += 1;
                let repeated = cursor.as_ref().is_some_and(|c| self.used.contains(c));
                let capped = truncated || (self.pages >= 8 && cursor.is_some());
                self.cursor = cursor.filter(|_| !repeated && !capped);
                format!(
                    "{} public song results; metadata only. {}",
                    self.rows.len(),
                    if repeated {
                        "Repeated cursor; stopped."
                    } else if capped {
                        "Result limit reached."
                    } else if self.cursor.is_some() {
                        "More available."
                    } else {
                        "End of results."
                    }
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
fn fixture(q: &str, cursor: Option<&str>) -> io::Result<Fetch> {
    use serde_json::json;
    match q {
        "refused" => return Ok(Fetch::Refused(429)),
        "unavailable" => return Ok(Fetch::Unavailable),
        _ => (),
    }
    let row = |id: &str, t: &str, restricted: bool| json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":id},"musicItemRendererDisplayPolicy":if restricted{"MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT"}else{"NORMAL"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":t}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Fixture artist"}]}}}],"menu":{"secret":"DO_NOT_FORWARD"}}});
    if let Some(c) = cursor {
        if c != "private_fixture_cursor" {
            return Ok(Fetch::Unavailable);
        }
        if q == "later-refused" {
            return Ok(Fetch::Refused(429));
        }
        let r = json!({"continuationContents":{"musicShelfContinuation":{"contents":[row("aaaaaaaaaaa","Duplicate across pages",false),row("ccccccccccc","Synthetic later song",false)],"continuations":[{"nextContinuationData":{"continuation":c}}]}}});
        return search_transport::next_response(r.to_string().as_bytes());
    }
    let r = json!({"responseContext":{"visitorData":"DO_NOT_FORWARD"},"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[row("aaaaaaaaaaa","Synthetic song",false),row("aaaaaaaaaaa","Duplicate",false),row("bbbbbbbbbbb","Restricted song",true)],"continuations":[{"nextContinuationData":{"continuation":"private_fixture_cursor"}}]}}]}}});
    search_transport::response(r.to_string().as_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    fn settle(d: &mut Discovery) {
        while d.rx.is_some() {
            d.poll();
            std::thread::yield_now();
        }
    }
    #[test]
    fn next_page_refusal_keeps_previous_results_and_revokes_cursor() {
        let mut d = Discovery::new();
        d.backend = fixture;
        d.enter();
        d.consent = true;
        d.query = "later-refused".into();
        d.submit().unwrap();
        settle(&mut d);
        d.more().unwrap();
        settle(&mut d);
        assert_eq!(d.rows.len(), 2);
        assert!(d.message.contains("429"));
        assert!(!d.has_more());
        assert!(d.submit().is_err());
        d.clear();
        assert!(d.rows.is_empty());
        assert!(d.cursor.is_none());
        assert!(d.used.is_empty());
    }
    #[test]
    fn edited_query_during_fetch_does_not_install_cursor() {
        let mut d = Discovery::new();
        d.backend = fixture;
        d.enter();
        d.consent = true;
        d.query = "abc".into();
        d.submit().unwrap();
        d.query = "new".into();
        settle(&mut d);
        assert!(d.rows.is_empty());
        assert!(!d.has_more());
        assert!(d.message.contains("Query changed"));
    }
    #[test]
    fn consent_request_clear_and_rate_limit() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        fn f(q: &str, c: Option<&str>) -> io::Result<Fetch> {
            CALLS.fetch_add(1, Ordering::SeqCst);
            fixture(q, c)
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
        assert!(d.has_more());
        d.query = "different".into();
        assert!(!d.has_more());
        assert!(d.more().is_err());
        d.query = "test".into();
        d.more().unwrap();
        while d.rx.is_some() {
            d.poll();
            std::thread::yield_now();
        }
        assert_eq!(d.rows.len(), 3);
        assert_eq!(d.rows[2].title, "Synthetic later song");
        assert!(!d.has_more());
        assert!(d.message.contains("Repeated cursor"));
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
        assert_eq!(CALLS.load(Ordering::SeqCst), 3);
    }
}
