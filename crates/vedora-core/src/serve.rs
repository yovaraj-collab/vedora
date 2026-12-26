//! How much of a document one request is answered with.

/// The most one ranged answer carries. A player asks again from where it ends.
pub const CHUNK: u64 = 4 * 1024 * 1024;

/// The first range a Range header asks for, as its first and last byte, or None to send it whole.
pub fn range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (first, last) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    let (start, end) = if first.trim().is_empty() {
        // "-500", the last five hundred
        let n: u64 = last.trim().parse().ok()?;
        (total.saturating_sub(n), total - 1)
    } else {
        let end = if last.trim().is_empty() { total - 1 } else { last.trim().parse().ok()? };
        (first.trim().parse().ok()?, end.min(total - 1))
    };
    (start <= end && start < total).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(range("bytes=-10", 1000), Some((990, 999)));
        assert_eq!(range("bytes=0-5000", 1000), Some((0, 999)));
        for bad in ["bytes=1000-", "bytes=9-3", "bytes=x-", "items=0-1", "bytes=0-1"] {
            assert_eq!(range(bad, if bad == "bytes=0-1" { 0 } else { 1000 }), None, "{bad}");
        }
    }
}
