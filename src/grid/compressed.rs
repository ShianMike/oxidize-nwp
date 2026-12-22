//! Forward-only selection from a bzip2 stream. Retain at most one message,
//! check its declared size and terminator, and stop before downloading later steps.
use super::remote::{Transfer, reserve};
use crate::{Client, artifact};
use anyhow::{Result, bail, ensure};
use bzip2::{Decompress, Status};

const MAX_EXPANDED: u64 = 256 * 1024 * 1024;
const MAX_MESSAGE: u64 = 128 * 1024 * 1024;

struct Messages {
    number: usize,
    target: usize,
    remaining: u64,
    data: Vec<u8>,
    length: usize,
}

impl Messages {
    fn push(&mut self, mut input: &[u8]) -> Result<bool> {
        while !input.is_empty() {
            let required = if self.length == 0 { 16 } else { self.length };
            let count = (required - self.data.len()).min(input.len());
            ensure!(
                count as u64 <= self.remaining,
                "expanded GRIB exceeds 256 MiB"
            );
            self.remaining -= count as u64;
            self.data.extend_from_slice(&input[..count]);
            input = &input[count..];
            if self.data.len() != required {
                continue;
            }
            if self.length == 0 {
                self.length =
                    artifact::message_size(self.data.as_slice().try_into()?, 0, MAX_MESSAGE)?
                        as usize;
                continue;
            }
            ensure!(
                self.data.ends_with(b"7777"),
                "missing GRIB terminator in compressed message {}",
                self.number
            );
            if self.number == self.target {
                return Ok(true);
            }
            self.number += 1;
            self.data.clear();
            self.length = 0;
        }
        Ok(false)
    }
}

pub(super) async fn message(
    client: &Client,
    url: &str,
    n: usize,
    transfer: &mut Transfer,
    left: &mut u64,
) -> Result<Vec<u8>> {
    let mut messages = Messages {
        number: 1,
        target: n,
        remaining: MAX_EXPANDED,
        data: vec![],
        length: 0,
    };
    let mut decoder = Decompress::new(false);
    let mut buf = vec![0; 64 * 1024];
    let mut start = 0;
    loop {
        let wanted = if start == 0 {
            512 * 1024
        } else {
            (transfer.object_bytes - start).min(1024 * 1024)
        };
        ensure!(wanted > 0, "missing message {n} in compressed stream");
        let requested = wanted.min(*left);
        ensure!(requested > 0, "compressed GRIB exceeds transfer limit");
        reserve(left, requested)?;
        let (chunk, size, tag) = client
            .read_window(url, start, start + requested - 1, start == 0)
            .await?;
        transfer.accept(size, tag, chunk.len())?;
        *left += requested - chunk.len() as u64;
        start += chunk.len() as u64;
        let mut input = chunk.as_slice();
        loop {
            let (before, after) = (decoder.total_in(), decoder.total_out());
            let status = decoder.decompress(input, &mut buf)?;
            let input_count = (decoder.total_in() - before) as usize;
            let produced = (decoder.total_out() - after) as usize;
            input = &input[input_count..];
            if messages.push(&buf[..produced])? {
                return Ok(messages.data);
            }
            if status == Status::StreamEnd {
                decoder = Decompress::new(false);
                if input.is_empty() {
                    break;
                }
                continue;
            }
            if input.is_empty() && produced < buf.len() {
                break;
            }
            ensure!(
                input_count > 0 || produced > 0,
                "bzip2 decoder made no progress"
            );
        }
        if start == size {
            bail!("compressed stream ended before complete message {n}");
        }
    }
}
