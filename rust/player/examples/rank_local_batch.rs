//! Offline evaluation adapter. One tab-separated numeric ABI frame per line in, zero-based
//! candidate positions separated by tabs out (empty line for no results, ERR for invalid).
//! Earmarked for synthetic IDs or licensed public fixture data, not a listening-history exporter.
use kakalist_player::recommend::wire::{rank_frame, MAX_WORDS};
use std::io::{self, BufRead, Read, Write};
fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut bytes = Vec::new();
    const MAX_LINE: usize = MAX_WORDS * 22 + 1;
    loop {
        bytes.clear();
        let n = (&mut input)
            .take((MAX_LINE + 1) as u64)
            .read_until(b'\n', &mut bytes)?;
        if n == 0 {
            break;
        }
        if n > MAX_LINE {
            if bytes.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            writeln!(output, "ERR")?;
            output.flush()?;
            continue;
        }
        let result = std::str::from_utf8(&bytes).ok().and_then(|line| {
            let fields: Vec<_> = line
                .trim_end()
                .split('\t')
                .take(MAX_WORDS + 1)
                .map(str::parse::<i64>)
                .collect::<Result<_, _>>()
                .ok()?;
            rank_frame(&fields)
        });
        if let Some(indices) = result {
            for (i, p) in indices.iter().enumerate() {
                if i > 0 {
                    write!(output, "\t")?;
                }
                write!(output, "{p}")?;
            }
            writeln!(output)?;
        } else {
            writeln!(output, "ERR")?;
        }
        output.flush()?;
    }
    Ok(())
}
