//! Restricted offline audio only. Compressed tracks are verified in a cancellable worker before any PCM reaches the device.
use rodio::{buffer::SamplesBuffer, Decoder, Source};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_FLAC, CODEC_TYPE_VORBIS},
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    probe::Hint,
};
type R<T> = Result<T, String>;
pub type Prepared = Box<dyn Source<Item = f32> + Send>;
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SAMPLES: usize = 24_000_000;
fn fail(s: &str) -> String {
    format!("Cannot decode local audio: {s}")
}
fn wav(f: &mut File, len: u64) -> R<()> {
    let mut h = [0; 12];
    f.read_exact(&mut h)
        .map_err(|_| fail("short RIFF header"))?;
    if &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return Err(fail("not standalone WAV"));
    }
    let end = 8 + u32::from_le_bytes(h[4..8].try_into().unwrap()) as u64;
    if end > len || end < 20 {
        return Err(fail("truncated RIFF envelope"));
    }
    let mut pos = 12;
    let mut data = false;
    let mut fmt = false;
    for _ in 0..16384 {
        if pos == end {
            break;
        }
        let mut chunk = [0; 8];
        f.seek(SeekFrom::Start(pos))
            .and_then(|_| f.read_exact(&mut chunk))
            .map_err(|_| fail("invalid RIFF chunk"))?;
        let n = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
        if pos + 8 + n > end {
            return Err(fail("truncated WAV payload"));
        }
        if &chunk[..4] == b"data" {
            data |= n > 0;
        }
        if &chunk[..4] == b"fmt " {
            fmt |= n >= 16;
        }
        pos += 8 + n;
        if pos < end {
            pos += n % 2;
        }
    }
    if pos != end || !fmt || !data {
        return Err(fail("incomplete WAV chunks"));
    }
    f.rewind().map_err(|e| e.to_string())
}
// Require all pages of one serial in order, valid CRCs, and an EOS with a finite sample position.
// This catches Ogg demuxers that otherwise resynchronize across corruption and silently omit a page.
fn ogg(b: &[u8], cancel: &AtomicBool) -> R<u64> {
    let mut table = [0u32; 256];
    for (i, x) in table.iter_mut().enumerate() {
        let mut k = (i as u32) << 24;
        for _ in 0..8 {
            k = if k & 0x80000000 != 0 {
                (k << 1) ^ 0x04c11db7
            } else {
                k << 1
            };
        }
        *x = k;
    }
    let (mut pos, mut serial, mut seq, mut end) = (0, None, 0u32, None);
    while pos < b.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(fail("cancelled"));
        }
        let h = b
            .get(pos..pos + 27)
            .ok_or_else(|| fail("truncated Ogg header"))?;
        if end.is_some() || &h[..4] != b"OggS" || h[4] != 0 || h[5] & !7 != 0 {
            return Err(fail("invalid/chained Ogg"));
        }
        let s = u32::from_le_bytes(h[14..18].try_into().unwrap());
        let n = u32::from_le_bytes(h[18..22].try_into().unwrap());
        if seq != n || serial.is_some_and(|v| v != s) || (pos == 0) != (h[5] & 2 != 0) {
            return Err(fail("missing or inconsistent Ogg page"));
        }
        serial = Some(s);
        seq = seq
            .checked_add(1)
            .ok_or_else(|| fail("too many Ogg pages"))?;
        let l = b
            .get(pos + 27..pos + 27 + usize::from(h[26]))
            .ok_or_else(|| fail("short Ogg lacing"))?;
        let stop = pos + 27 + l.len() + l.iter().map(|i| usize::from(*i)).sum::<usize>();
        let page = b.get(pos..stop).ok_or_else(|| fail("short Ogg page"))?;
        let mut crc = 0;
        for (i, v) in page.iter().enumerate() {
            let v = if (22..26).contains(&i) { 0 } else { *v };
            crc = (crc << 8) ^ table[((crc >> 24) as u8 ^ v) as usize];
        }
        if crc != u32::from_le_bytes(h[22..26].try_into().unwrap()) {
            return Err(fail("Ogg page checksum mismatch"));
        }
        if h[5] & 4 != 0 {
            end = Some(u64::from_le_bytes(h[6..14].try_into().unwrap()));
        }
        pos = stop;
    }
    end.filter(|v| *v > 0 && *v < u64::MAX)
        .ok_or_else(|| fail("missing Ogg end-of-stream"))
}
pub fn prepare(path: &Path, cancel: &AtomicBool) -> R<Prepared> {
    let mut f = File::open(path).map_err(|_| fail("file missing"))?;
    let len = f.metadata().map_err(|_| fail("no file size"))?.len();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "wav" {
        if len > 512 * 1024 * 1024 {
            return Err(fail("WAV file size limit"));
        }
        wav(&mut f, len)?;
        return Ok(Box::new(
            Decoder::try_from(f).map_err(|e| fail(&e.to_string()))?,
        ));
    }
    if !matches!(ext.as_str(), "flac" | "ogg") || len > MAX_BYTES {
        return Err(fail("choose WAV, FLAC or Ogg Vorbis within the file limit"));
    }
    let mut bytes = vec![];
    f.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail("input read"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(fail("file grew beyond size limit"));
    }
    let ogg_len = if ext == "ogg" {
        Some(ogg(&bytes, cancel)?)
    } else {
        if !bytes.starts_with(b"fLaC") {
            return Err(fail("not FLAC"));
        }
        None
    };
    let media = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            media,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &Default::default(),
        )
        .map_err(|e| fail(&e.to_string()))?
        .format;
    let track = format
        .default_track()
        .ok_or_else(|| fail("no audio track"))?;
    let id = track.id;
    let params = &track.codec_params;
    if (ogg_len.is_some() && params.codec != CODEC_TYPE_VORBIS)
        || (ogg_len.is_none() && params.codec != CODEC_TYPE_FLAC)
    {
        return Err(fail("unsupported audio codec"));
    }
    let expected = ogg_len
        .or(params.n_frames)
        .ok_or_else(|| fail("no supported finite duration"))?;
    if expected == 0 || expected > MAX_SAMPLES as u64 {
        return Err(fail("track exceeds decoded sample limit"));
    }
    let mut dec = symphonia::default::get_codecs()
        .make(params, &DecoderOptions { verify: true })
        .map_err(|e| fail(&e.to_string()))?;
    let mut pcm = Vec::new();
    let mut spec = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(fail("cancelled"));
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(fail(&e.to_string())),
        };
        if packet.track_id() != id {
            return Err(fail("multiple audio streams unsupported"));
        }
        let frames = dec.decode(&packet).map_err(|e| fail(&e.to_string()))?;
        let sig = *frames.spec();
        let channels = sig.channels.count();
        if channels == 0
            || channels > 8
            || !(8000..=192000).contains(&sig.rate)
            || spec.is_some_and(|v| v != sig)
        {
            return Err(fail("unsupported or changing channel/rate"));
        }
        if frames.capacity().saturating_mul(channels) > MAX_SAMPLES
            || pcm
                .len()
                .saturating_add(frames.frames().saturating_mul(channels))
                > MAX_SAMPLES
        {
            return Err(fail("decoded sample budget exceeded"));
        }
        let mut buf = SampleBuffer::<f32>::new(frames.capacity() as u64, sig);
        buf.copy_interleaved_ref(frames);
        if buf.samples().iter().any(|s| !s.is_finite()) {
            return Err(fail("non-finite sample"));
        }
        pcm.extend_from_slice(buf.samples());
        spec = Some(sig);
    }
    if dec.finalize().verify_ok == Some(false) {
        return Err(fail("FLAC audio checksum mismatch"));
    }
    let sig = spec.ok_or_else(|| fail("empty compressed stream"))?;
    let ch = sig.channels.count();
    let actual = pcm.len() / ch;
    if actual != expected as usize {
        return Err(fail(&format!(
            "decoded frame count mismatch ({actual} vs {expected})"
        )));
    }
    Ok(Box::new(SamplesBuffer::new(ch as u16, sig.rate, pcm)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_ogg_never_looks_like_a_clean_end() {
        let c = AtomicBool::new(false);
        for b in [&b""[..], &b"OggS"[..], &[0; 32][..]] {
            assert!(ogg(b, &c).is_err());
        }
    }
}
