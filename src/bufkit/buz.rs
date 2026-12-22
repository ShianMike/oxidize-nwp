//! Iowa State SREF files contain a single .buf member.
use anyhow::{Result, ensure};

pub(super) fn unpack(b: &[u8]) -> Result<Vec<u8>> {
    ensure!(b.len() <= super::MAX_FILE, "BUZ archive too large");
    crate::single_zip::decode(b, b".buf", 32 * 1024 * 1024, |reader| {
        let mut out = Vec::new();
        reader.read_to_end(&mut out)?;
        Ok(out)
    })
}
