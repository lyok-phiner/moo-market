use std::io::{self, Write};
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TraceWriterState {
    pub(crate) write_calls: u64,
    pub(crate) flush_calls: u64,
    pub(crate) total_bytes: u64,
    pub(crate) kitty_sequence_count: u64,
    pub(crate) kitty_bytes_estimate: u64,
    pub(crate) last_write_size: usize,
    pub(crate) writes_containing_kitty: u64,
    pub(crate) kitty_fragments_since_summary: u64,
    pub(crate) bytes_since_summary: u64,
    pub(crate) writes_since_summary: u64,
}

pub struct TraceWriter<W> {
    inner: W,
    state: TraceWriterState,
    enabled: bool,
    suffix: [u8; 2],
    suffix_len: usize,
}

impl<W> TraceWriter<W> {
    pub fn new(inner: W, enabled: bool) -> Self {
        Self {
            inner,
            state: TraceWriterState::default(),
            enabled,
            suffix: [0; 2],
            suffix_len: 0,
        }
    }

    pub fn state(&self) -> TraceWriterState {
        self.state
    }

    fn observe(&mut self, bytes: &[u8]) {
        if !self.enabled {
            return;
        }
        self.state.write_calls += 1;
        self.state.total_bytes += bytes.len() as u64;
        self.state.last_write_size = bytes.len();
        self.state.bytes_since_summary += bytes.len() as u64;
        self.state.writes_since_summary += 1;
        let mut kitty_count = 0u64;
        let mut previous = self.suffix_len;
        for &byte in bytes {
            if previous == 2 && self.suffix == [0x1b, 0x5f] && byte == 0x47 {
                kitty_count += 1;
            }
            self.suffix[0] = self.suffix[1];
            self.suffix[1] = byte;
            previous = previous.saturating_add(1).min(2);
        }
        if kitty_count > 0 {
            self.state.kitty_sequence_count += kitty_count;
            self.state.kitty_fragments_since_summary += kitty_count;
            self.state.writes_containing_kitty += 1;
            self.state.kitty_bytes_estimate += bytes.len() as u64;
        }
        self.suffix_len = previous.min(2);
    }
}

impl<W: Write> Write for TraceWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.observe(&buf[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        let result = self.inner.flush();
        if self.enabled {
            self.state.flush_calls += 1;
            let has_new_data =
                self.state.bytes_since_summary > 0 || self.state.kitty_fragments_since_summary > 0;
            if result.is_err() || has_new_data {
                tracing::info!(
                    target: "timeline_refresh",
                    stage = "STDOUT_FRAME_SUMMARY",
                    flush_call = self.state.flush_calls,
                    write_calls_since_last_summary = self.state.writes_since_summary,
                    bytes_since_last_summary = self.state.bytes_since_summary,
                    kitty_fragments_since_last_summary = self.state.kitty_fragments_since_summary,
                    writes_containing_kitty = self.state.writes_containing_kitty,
                    total_bytes = self.state.total_bytes,
                    kitty_sequence_count = self.state.kitty_sequence_count,
                    success = result.is_ok(),
                    timestamp = ?Instant::now(),
                    "TIMELINE_REFRESH_TRACE"
                );
                self.state.bytes_since_summary = 0;
                self.state.kitty_fragments_since_summary = 0;
                self.state.writes_since_summary = 0;
            }
        }
        result
    }
}

pub fn enabled() -> bool {
    std::env::var("MOO_STDOUT_TRACE").as_deref() == Ok("1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[derive(Default)]
    struct Sink {
        bytes: Vec<u8>,
        flushes: usize,
        partial: Option<usize>,
        write_error: bool,
        flush_error: bool,
    }

    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.write_error {
                return Err(io::Error::other("write failure"));
            }
            let count = self.partial.unwrap_or(bytes.len()).min(bytes.len());
            self.bytes.extend_from_slice(&bytes[..count]);
            Ok(count)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            if self.flush_error {
                Err(io::Error::other("flush failure"))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn trace_writer_forwards_bytes_unchanged() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.write_all(b"abc").unwrap();
        assert_eq!(writer.inner.bytes, b"abc");
    }

    #[test]
    fn trace_writer_propagates_partial_write_result() {
        let mut sink = Sink {
            partial: Some(2),
            ..Default::default()
        };
        let mut writer = TraceWriter::new(&mut sink, true);
        assert_eq!(writer.write(b"abcd").unwrap(), 2);
        assert_eq!(sink.bytes, b"ab");
    }

    #[test]
    fn trace_writer_propagates_write_error() {
        let sink = Sink {
            write_error: true,
            ..Default::default()
        };
        let mut writer = TraceWriter::new(sink, true);
        assert!(writer.write(b"x").is_err());
    }

    #[test]
    fn trace_writer_propagates_flush_error() {
        let sink = Sink {
            flush_error: true,
            ..Default::default()
        };
        let mut writer = TraceWriter::new(sink, true);
        assert!(writer.flush().is_err());
    }

    #[test]
    fn trace_writer_counts_flushes() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.flush().unwrap();
        writer.flush().unwrap();
        assert_eq!(writer.state().flush_calls, 2);
    }

    #[test]
    fn trace_writer_detects_kitty_sequence() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.write_all(b"\x1b_Gq=2").unwrap();
        assert_eq!(writer.state().kitty_sequence_count, 1);
    }

    #[test]
    fn trace_writer_detects_sequence_split_across_writes() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.write_all(b"\x1b_").unwrap();
        writer.write_all(b"Gq=2").unwrap();
        assert_eq!(writer.state().kitty_sequence_count, 1);
    }

    #[test]
    fn many_fragments_are_counted_without_per_fragment_path() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.write_all(b"\x1b_G\x1b_G\x1b_G").unwrap();
        assert_eq!(writer.state().kitty_sequence_count, 3);
        assert_eq!(writer.state().writes_containing_kitty, 1);
    }

    #[test]
    fn empty_flush_has_no_summary_counters() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.flush().unwrap();
        assert_eq!(writer.state().bytes_since_summary, 0);
    }

    #[test]
    fn trace_writer_ignores_non_kitty_escape_sequences() {
        let mut writer = TraceWriter::new(Sink::default(), true);
        writer.write_all(b"\x1b[2J\x1b]0;title\x07").unwrap();
        assert_eq!(writer.state().kitty_sequence_count, 0);
    }

    #[test]
    fn disabled_trace_writer_has_no_diagnostic_events() {
        let mut writer = TraceWriter::new(Sink::default(), false);
        writer.write_all(b"\x1b_G").unwrap();
        writer.flush().unwrap();
        assert_eq!(writer.state(), TraceWriterState::default());
    }
}
