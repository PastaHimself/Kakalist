//! Test-only executable, not installed or referenced by production configuration.
use std::{io, net::SocketAddr, time::Duration};
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() != Some("bridge-media-range-v1") {
        return Err(io::Error::other("fixture protocol required"));
    }
    kakalist_player::media_range::bridge(io::stdin().lock(), io::stdout().lock(), |url| {
        let addr: SocketAddr = url
            .strip_prefix("http://")
            .and_then(|s| s.strip_suffix("/kakalist-test/generated.wav"))
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::other("fixture path required"))?;
        if addr.ip() != std::net::Ipv4Addr::LOCALHOST || addr.port() == 0 {
            return Err(io::Error::other("loopback fixture only"));
        }
        Ok(ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(2))
            .build())
    })
}
