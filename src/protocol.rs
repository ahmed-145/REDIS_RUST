use std::io::{self, ErrorKind};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid request")
}

fn length(line: &[u8], marker: u8) -> io::Result<usize> {
    let digits = line
        .strip_prefix(&[marker])
        .and_then(|s| s.strip_suffix(b"\r\n"))
        .ok_or_else(invalid)?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(invalid());
    }
    digits
        .iter()
        .try_fold(0usize, |n, d| {
            n.checked_mul(10)?.checked_add((d - b'0') as usize)
        })
        .ok_or_else(invalid)
}

/// Consume exactly one request, leaving any pipelined bytes buffered.
pub async fn read_request<R: AsyncBufRead + Unpin>(
    reader: &mut R,
) -> io::Result<Option<Vec<Vec<u8>>>> {
    let mut line = Vec::new();
    if reader.take(65536).read_until(b'\n', &mut line).await? == 0 {
        return Ok(None);
    }
    if !line.ends_with(b"\n") {
        return Err(invalid());
    }
    if !line.starts_with(b"*") {
        let args: Vec<_> = line
            .split(u8::is_ascii_whitespace)
            .filter(|s| !s.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
        return if args.is_empty() {
            Err(invalid())
        } else {
            Ok(Some(args))
        };
    }
    let count = length(&line, b'*')?;
    if !(1..=1024).contains(&count) {
        return Err(invalid());
    }
    let mut remaining = 16 * 1024 * 1024;
    let mut args = Vec::with_capacity(count);
    for _ in 0..count {
        line.clear();
        reader.take(32).read_until(b'\n', &mut line).await?;
        let size = length(&line, b'$')?;
        if size > remaining {
            return Err(invalid());
        }
        remaining -= size;
        let mut data = Vec::new();
        reader.take(size as u64 + 2).read_to_end(&mut data).await?;
        if data.len() != size + 2 || !data.ends_with(b"\r\n") {
            return Err(invalid());
        }
        data.truncate(size);
        args.push(data);
    }
    Ok(Some(args))
}
