//! Local v1 host protocol. One connection is one lease; stdin EOF closes it.
//! Only snapshot IDs, occurrence numbers and decoder observations cross this boundary.
use super::{app_session::ApplicationSessionV1 as Session, invalid, Library};
use std::io::{self, BufRead, Read, Write};
fn num<T: std::str::FromStr>(v: &str) -> io::Result<T> {
    v.parse().map_err(|_| invalid("invalid numeric field"))
}
pub fn serve(lib: &Library, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut session: Option<Session> = None;
    loop {
        let mut line = Vec::new();
        let n = (&mut input).take(257).read_until(b'\n', &mut line)?;
        if n == 0 {
            if let Some(mut s) = session {
                s.flush()?
            };
            return Ok(());
        }
        if n > 256 || line.pop() != Some(b'\n') || !line.is_ascii() {
            return Err(invalid("invalid session frame"));
        }
        let text = std::str::from_utf8(&line).map_err(|_| invalid("invalid text"))?;
        let a: Vec<_> = text.split(' ').collect();
        if session.is_none() {
            let s = match a.as_slice() {
                ["start", id, i] => Session::start(lib, id, num(i)?)?,
                ["restore"] => Session::restore(lib)?,
                _ => return Err(invalid("session start required")),
            };
            let r = s.resume_point();
            writeln!(
                output,
                "v1 {} {} {} {} {} {} {} {}",
                s.playlist_id(),
                s.index(),
                s.count(),
                s.generation(),
                r.map_or(0, |x| x.position_ms),
                r.map_or(0, |x| x.duration_ms),
                r.map_or(0, |x| u8::from(x.paused)),
                s.fingerprint()
            )?;
            session = Some(s)
        } else if let Some(s) = session.as_mut() {
            match a.as_slice() {
                ["open", g, d] => {
                    if !s.open(num(g)?, num(d)?) {
                        return Err(invalid("media changed"));
                    }
                }
                ["sample", g, ms, p] if *p == "0" || *p == "1" => {
                    let g = num(g)?;
                    s.set_paused(g, *p == "1");
                    s.observed(g, num(ms)?)?;
                }
                ["select", g, i] => {
                    let i: usize = num(i)?;
                    if num::<u64>(g)? != s.generation()
                        || i >= s.count()
                        || !s.jump(i as i32 - s.index() as i32)
                    {
                        return Err(invalid("selection mismatch"));
                    }
                }
                ["close"] => {
                    s.flush()?;
                    writeln!(output, "ok")?;
                    output.flush()?;
                    return Ok(());
                }
                _ => return Err(invalid("unsupported session event")),
            };
            writeln!(output, "ok {}", s.generation())?;
        }
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Cursor};
    #[test]
    fn protocol_validates_bounded_frames_and_carries_exact_occurrence() {
        let root = std::env::temp_dir().join(format!("kk-host-{}", std::process::id()));
        struct Clean(std::path::PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        fs::create_dir(&root).unwrap();
        let _cleanup = Clean(root.clone());
        let lib = Library::open(root.join("lib")).unwrap();
        let p = root.join("q.m3u");
        fs::write(root.join("a.wav"), b"audio fixture").unwrap();
        fs::write(&p, b"a.wav\na.wav\n").unwrap();
        let id = lib.import(&p).unwrap().entry.id;
        let mut out = Vec::new();
        serve(
            &lib,
            Cursor::new(format!(
                "start {id} 1\nopen 1 15000\nsample 1 4000 1\nclose\n"
            )),
            &mut out,
        )
        .unwrap();
        assert!(std::str::from_utf8(&out)
            .unwrap()
            .starts_with(&format!("v1 {id} 1 2 1 0 0 0 ")));
        out.clear();
        serve(&lib, Cursor::new(b"restore\nclose\n"), &mut out).unwrap();
        assert!(std::str::from_utf8(&out)
            .unwrap()
            .starts_with(&format!("v1 {id} 1 2 1 4000 15000 1 ")));
        for bad in [
            vec![b'a'; 257],
            b"restore".to_vec(),
            b"restore\nopen 1 12000\n".to_vec(),
            b"restore\nselect 1 2\n".to_vec(),
            b"restore\nsample 1 100 password\n".to_vec(),
        ] {
            assert!(serve(&lib, Cursor::new(bad), Vec::new()).is_err());
        }
    }
}
