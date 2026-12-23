//! `Range` requests for file downloads, so a video can seek without being sent (or, in a protected zone,
//! decrypted) from the start every time. Only a single byte range is served; anything else is answered with
//! the whole file, which a client must accept.

/// What a request asks of a body that is `len` bytes long.
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// No usable `Range` header: send everything.
    Whole,
    /// First and last byte, both included, already clamped to the body.
    Part(u64, u64),
    /// The range starts past the end (or the body is empty): answer 416.
    Unsatisfiable,
}

pub fn parse(header: Option<&str>, len: u64) -> Wanted {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else { return Wanted::Whole };
    // Several ranges are legal but rare; the whole file is a valid answer to them.
    let Some((from, to)) = spec.trim().split_once('-').filter(|_| !spec.contains(',')) else { return Wanted::Whole };
    let (from, to) = (from.trim(), to.trim());
    if len == 0 {
        return if from.is_empty() && to.is_empty() { Wanted::Whole } else { Wanted::Unsatisfiable };
    }
    let (start, end) = match (from.parse::<u64>(), to.parse::<u64>()) {
        // "-500": the last 500 bytes.
        (Err(_), Ok(n)) if from.is_empty() => {
            if n == 0 {
                return Wanted::Unsatisfiable;
            }
            (len.saturating_sub(n), len - 1)
        }
        (Ok(start), Err(_)) if to.is_empty() => (start, len - 1),
        (Ok(start), Ok(end)) if start <= end => (start, end.min(len - 1)),
        _ => return Wanted::Whole,
    };
    if start >= len { Wanted::Unsatisfiable } else { Wanted::Part(start, end) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_clamped_to_the_body_and_a_suffix_counts_from_the_end() {
        assert_eq!(parse(None, 100), Wanted::Whole);
        assert_eq!(parse(Some("bytes=0-9"), 100), Wanted::Part(0, 9));
        assert_eq!(parse(Some("bytes=90-"), 100), Wanted::Part(90, 99));
        assert_eq!(parse(Some("bytes=90-500"), 100), Wanted::Part(90, 99));
        assert_eq!(parse(Some("bytes=-10"), 100), Wanted::Part(90, 99));
        assert_eq!(parse(Some("bytes=-500"), 100), Wanted::Part(0, 99));
    }

    #[test]
    fn what_cannot_be_served_is_refused_and_what_is_not_understood_gets_the_whole_body() {
        assert_eq!(parse(Some("bytes=100-"), 100), Wanted::Unsatisfiable);
        assert_eq!(parse(Some("bytes=-0"), 100), Wanted::Unsatisfiable);
        assert_eq!(parse(Some("bytes=0-1"), 0), Wanted::Unsatisfiable);
        for odd in ["items=0-1", "bytes=5-2", "bytes=a-b", "bytes=0-1,5-6", "bytes=", "bytes=-"] {
            assert_eq!(parse(Some(odd), 100), Wanted::Whole, "{odd}");
        }
    }
}
