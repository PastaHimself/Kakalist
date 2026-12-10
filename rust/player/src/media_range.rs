//! One anonymous direct-media byte-range request. No resolver profiles, cookies, signed URLs or credentials.
use std::{
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs},
    time::Duration,
};
const CAP: u64 = 4 * 1024 * 1024;
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid public media request or range",
    )
}
fn usable(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !matches!(
        (a, b, c),
        (0 | 10 | 127 | 224..=255, _, _)
            | (100, 64..=127, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 168 | 0 | 88 | 2, _)
            | (198, 18 | 19, _)
            | (198, 51, 100)
            | (203, 0, 113)
    )
}
fn origin(s: &str) -> Option<&str> {
    if s.len() > 2048
        || !s.is_ascii()
        || s.bytes().any(|b| b <= 32 || b == 127)
        || s.contains(['?', '#', '@', '\\', '%'])
        || s.contains("..")
    {
        return None;
    }
    ["upload.wikimedia.org", "download.blender.org"]
        .into_iter()
        .find(|h| {
            let prefix = if *h == "upload.wikimedia.org" {
                "/wikipedia/commons/"
            } else {
                "/peach/"
            };
            s.strip_prefix(&format!("https://{h}{prefix}"))
                .is_some_and(|path| !path.is_empty())
        })
}
pub fn production(url: &str) -> io::Result<ureq::Agent> {
    let host = origin(url).ok_or_else(invalid)?.to_owned();
    Ok(ureq::AgentBuilder::new()
        .user_agent("Kakalist/0.1 (https://github.com/PastaHimself/Kakalist)")
        .redirects(0)
        .timeout(Duration::from_secs(8))
        .resolver(move |addr: &str| {
            if addr != format!("{host}:443") {
                return Err(invalid());
            }
            let addrs: Vec<SocketAddr> = addr
                .to_socket_addrs()?
                .filter(|a| matches!(a.ip(),IpAddr::V4(v) if usable(v)))
                .collect();
            if addrs.is_empty() {
                Err(invalid())
            } else {
                Ok(addrs)
            }
        })
        .build())
}
pub fn bridge(
    input: impl Read,
    mut out: impl Write,
    agent: impl FnOnce(&str) -> io::Result<ureq::Agent>,
) -> io::Result<()> {
    let mut buf = vec![];
    input.take(2090).read_to_end(&mut buf)?;
    if buf.len() < 28 || &buf[..8] != b"KKARG1\r\n" {
        return Err(invalid());
    }
    let start = u64::from_be_bytes(buf[8..16].try_into().unwrap());
    let end = u64::from_be_bytes(buf[16..24].try_into().unwrap());
    let len = u32::from_be_bytes(buf[24..28].try_into().unwrap()) as usize;
    if len > 2048
        || buf.len() != 28 + len
        || start > end
        || end >= i64::MAX as u64
        || end - start >= CAP
    {
        return Err(invalid());
    }
    let url = std::str::from_utf8(&buf[28..]).map_err(|_| invalid())?;
    let http = agent(url)?;
    let res = http
        .get(url)
        .set("Range", &format!("bytes={start}-{end}"))
        .set("Accept-Encoding", "identity")
        .call();
    let r = match res {
        Ok(r) if r.status() == 206 => r,
        // Never emit a Location header or replay a redirect via the fallback transport.
        Ok(r) if (300..400).contains(&r.status()) => {
            out.write_all(b"KKRNG1\r\n")?;
            out.write_all(&r.status().to_be_bytes())?;
            return out.flush();
        }
        Err(ureq::Error::Status(code, _)) if matches!(code, 401 | 403 | 404 | 410 | 416 | 429) => {
            out.write_all(b"KKRNG1\r\n")?;
            out.write_all(&code.to_be_bytes())?;
            return out.flush();
        }
        _ => return Err(invalid()),
    };
    if r.header("Content-Encoding")
        .is_some_and(|enc| !enc.eq_ignore_ascii_case("identity"))
    {
        return Err(invalid());
    }
    let range = r
        .header("Content-Range")
        .and_then(|s| s.strip_prefix("bytes "))
        .ok_or_else(invalid)?;
    let (pair, total) = range.split_once('/').ok_or_else(invalid)?;
    let (first, last) = pair.split_once('-').ok_or_else(invalid)?;
    let n = |s: &str| s.parse::<u64>().map_err(|_| invalid());
    let (first, last, total) = (n(first)?, n(last)?, n(total)?);
    if total == 0
        || total > i64::MAX as u64
        || first != start
        || first > last
        || last != end.min(total - 1)
    {
        return Err(invalid());
    }
    let size = last - first + 1;
    if r.header("Content-Length")
        .is_some_and(|v| n(v).ok() != Some(size))
    {
        return Err(invalid());
    }
    let mut data = Vec::new();
    r.into_reader().take(size + 1).read_to_end(&mut data)?;
    if data.len() as u64 != size {
        return Err(invalid());
    }
    out.write_all(b"KKRNG1\r\n")?;
    out.write_all(&206u16.to_be_bytes())?;
    for i in [first, last, total] {
        out.write_all(&i.to_be_bytes())?;
    }
    out.write_all(&data)?;
    out.flush()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_bounds_are_refused_before_any_http_client_exists() {
        for (a, b) in [(52u64, 50), (0, CAP), (0, u64::MAX)] {
            let mut req = b"KKARG1\r\n".to_vec();
            req.extend_from_slice(&a.to_be_bytes());
            req.extend_from_slice(&b.to_be_bytes());
            req.extend_from_slice(&0u32.to_be_bytes());
            let mut result = vec![];
            assert!(bridge(req.as_slice(), &mut result, |_| panic!(
                "invalid frame contacted a client"
            ))
            .is_err());
            assert!(result.is_empty());
        }
    }
    #[test]
    fn production_only_accepts_named_public_origins_and_clean_paths() {
        for bad in [
            "http://127.0.0.1:9999/kakalist-test/generated.wav",
            "https://download.blender.org.evil/peach/x",
            "https://download.blender.org/peach/../x",
            "https://upload.wikimedia.org/wikipedia/commons/x?token=y",
            "https://download.blender.org/peach/%2e",
            "https://download.blender.org@127.0.0.1/peach/x",
        ] {
            assert!(origin(bad).is_none());
        }
        assert!(origin("https://download.blender.org/peach/example.wav").is_some());
        for ip in [
            "127.0.0.1",
            "10.0.0.8",
            "169.254.169.254",
            "100.64.0.2",
            "192.168.0.1",
            "198.19.0.1",
            "224.1.1.1",
            "0.0.0.0",
            "203.0.113.6",
        ] {
            assert!(!usable(ip.parse().unwrap()));
        }
        assert!(usable("8.8.8.8".parse().unwrap()));
    }
}

// QA-only closed origin. Neither the production CLI nor its normal GUI includes this entry point.
// One bounded full representation via a standards-based Range GET; not adaptive/continuous streaming.
#[cfg(feature = "fixture-audio")]
pub fn fixture_wave(port: u16) -> io::Result<Vec<u8>> {
    const LIMIT: u64 = 512 * 1024;
    if port < 1024 {
        return Err(invalid());
    }
    let url = format!("http://127.0.0.1:{port}/generated.wav");
    let mut req = b"KKARG1\r\n".to_vec();
    req.extend(0u64.to_be_bytes());
    req.extend((LIMIT - 1).to_be_bytes());
    req.extend((url.len() as u32).to_be_bytes());
    req.extend(url.as_bytes());
    let mut out = vec![];
    bridge(req.as_slice(), &mut out, |s| {
        if s != url {
            return Err(invalid());
        }
        Ok(ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(4))
            .redirects(0)
            .build())
    })?;
    if out.len() < 34 || &out[..10] != b"KKRNG1\r\n\x00\xce" {
        return Err(invalid());
    }
    let total = u64::from_be_bytes(out[26..34].try_into().map_err(|_| invalid())?);
    if total > LIMIT || total as usize != out.len() - 34 {
        return Err(invalid());
    }
    Ok(out.split_off(34))
}
