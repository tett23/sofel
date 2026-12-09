//! The `--batch` input of `sofel-subset` (ADR 0022) and `sofel-shape`
//! (ADR 0190), as HarfBuzz 15.1.0's `batch_main` (`util/batch.hh`, MIT)
//! reads it: each line of standard input is a command line, its
//! arguments separated by `;` (runs of `;` count as one), at most 63 of
//! them; lines are read in pieces of at most 4091 bytes as `fgets` into
//! HarfBuzz's buffer.

use std::cell::RefCell;
use std::io::BufRead;

/// The arguments of the next line of `stdin`; `None` at the end of
/// input.
pub(crate) fn next_args(stdin: &RefCell<&mut dyn BufRead>) -> Option<Vec<String>> {
    let chunk = read_chunk(stdin)?;
    let line = chunk.strip_suffix(b"\n").unwrap_or(&chunk);
    let line = line.split(|&b| b == 0).next().unwrap_or(&[]);
    Some(split_batch_line(&String::from_utf8_lossy(line)))
}

/// One `fgets` into a 4092-byte buffer: up to and including a newline, at
/// most 4091 bytes; `None` at the end of input.
fn read_chunk(stdin: &RefCell<&mut dyn BufRead>) -> Option<Vec<u8>> {
    const MAX: usize = 4091;
    let mut r = stdin.borrow_mut();
    let mut chunk = Vec::new();
    while chunk.len() < MAX {
        let buf = match r.fill_buf() {
            Ok(b) => b,
            Err(_) => break,
        };
        if buf.is_empty() {
            break;
        }
        let room = MAX.saturating_sub(chunk.len());
        let take = buf
            .iter()
            .take(room)
            .position(|&b| b == b'\n')
            .map_or(buf.len().min(room), |i| i.saturating_add(1));
        chunk.extend_from_slice(buf.get(..take).unwrap_or(&[]));
        let newline = chunk.last() == Some(&b'\n');
        r.consume(take);
        if newline {
            break;
        }
    }
    if chunk.is_empty() { None } else { Some(chunk) }
}

/// Splits a batch line as `batch_main` does.
fn split_batch_line(line: &str) -> Vec<String> {
    const MAX_ARGS: usize = 63;
    let mut args = Vec::new();
    let mut rest = line;
    loop {
        match rest
            .find(';')
            .filter(|_| args.len() < MAX_ARGS.saturating_sub(1))
        {
            Some(i) => {
                args.push(rest.get(..i).unwrap_or("").to_string());
                rest = rest
                    .get(i.saturating_add(1)..)
                    .unwrap_or("")
                    .trim_start_matches(';');
            }
            None => {
                args.push(rest.to_string());
                return args;
            }
        }
    }
}
