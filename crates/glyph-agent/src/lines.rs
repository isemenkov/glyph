/// The longest line a message may have, without its break.
pub const MAX_LINE: usize = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TooLong;

/// Splits a stream into lines, blank ones left out.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    buffer: Vec<u8>,
    /// In a line over `MAX_LINE`, already reported.
    skipping: bool,
}

impl Lines {
    /// The lines `bytes` completes; the stream may be split anywhere.
    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<Result<Vec<u8>, TooLong>> {
        let mut out = Vec::new();
        let mut rest = bytes;
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            self.push(&rest[..end], &mut out);
            out.extend(self.finish().map(Ok));
            rest = &rest[end + 1..];
        }
        self.push(rest, &mut out);
        out
    }

    /// The line under way, as the stream ended or its break was read.
    pub(crate) fn finish(&mut self) -> Option<Vec<u8>> {
        self.skipping = false;
        let line = std::mem::take(&mut self.buffer);
        (!line.trim_ascii().is_empty()).then_some(line)
    }

    fn push(&mut self, part: &[u8], out: &mut Vec<Result<Vec<u8>, TooLong>>) {
        if self.skipping {
            return;
        }
        if self.buffer.len() + part.len() > MAX_LINE {
            self.skipping = true;
            self.buffer = Vec::new();
            out.push(Err(TooLong));
            return;
        }
        self.buffer.extend_from_slice(part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(lines: &[&str]) -> Vec<Result<Vec<u8>, TooLong>> {
        lines
            .iter()
            .map(|line| Ok(line.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn every_split_gives_the_same_lines() {
        let stream = "{}\n\n \r\n[\"é\"]\r\nlast\n".as_bytes();
        for at in 0..=stream.len() {
            let mut lines = Lines::default();
            let mut got = lines.feed(&stream[..at]);
            got.extend(lines.feed(&stream[at..]));
            assert_eq!(got, ok(&["{}", "[\"é\"]\r", "last"]), "split at {at}");
            assert_eq!(lines.finish(), None);
        }
    }

    #[test]
    fn a_last_line_needs_no_break() {
        let mut lines = Lines::default();
        assert_eq!(lines.feed(b"a\nb"), ok(&["a"]));
        assert_eq!(lines.finish(), Some(b"b".to_vec()));
        assert_eq!(lines.finish(), None);
    }

    #[test]
    fn a_line_of_64_mib_is_read_and_a_longer_one_skipped() {
        let mut lines = Lines::default();
        let long = vec![b'x'; 67_108_864];
        assert_eq!(lines.feed(&long), Vec::new());
        assert_eq!(lines.feed(b"\n").len(), 1);

        assert_eq!(lines.feed(&long), Vec::new());
        assert_eq!(lines.feed(b"x"), vec![Err(TooLong)]);
        assert_eq!(lines.buffer.capacity(), 0);
        assert_eq!(lines.feed(&long), Vec::new());
        assert_eq!(lines.feed(b"x\nok\n"), ok(&["ok"]));
    }

    #[test]
    fn a_stream_that_ends_in_a_skipped_line_starts_anew() {
        let mut lines = Lines::default();
        assert_eq!(lines.feed(&vec![b'x'; MAX_LINE + 1]), vec![Err(TooLong)]);
        assert_eq!(lines.finish(), None);
        assert_eq!(lines.feed(b"ok\n"), ok(&["ok"]));
    }
}
