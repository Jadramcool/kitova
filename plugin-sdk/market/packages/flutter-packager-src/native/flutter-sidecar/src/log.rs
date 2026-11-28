use std::collections::VecDeque;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::thread;

pub const DEFAULT_PAGE_LIMIT: usize = 5_000;
const MAX_LINE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, serde::Serialize)]
pub struct LogLine {
    pub stream: String,
    pub text: String,
}

pub struct LogBuffer {
    lines: VecDeque<LogLine>,
    first_seq: u64,
    next_seq: u64,
    bytes: usize,
    max_lines: usize,
    max_bytes: usize,
}

#[derive(Clone)]
pub struct LogPage {
    pub lines: Vec<LogLine>,
    pub next_cursor: u64,
    pub dropped_before: u64,
}

impl LogBuffer {
    pub fn new(max_lines: usize, max_bytes: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            first_seq: 0,
            next_seq: 0,
            bytes: 0,
            max_lines: max_lines.max(1),
            max_bytes: max_bytes.max(1024),
        }
    }

    pub fn push(&mut self, stream: &str, text: String) {
        let text = truncate_utf8(text, MAX_LINE_BYTES);
        self.bytes = self.bytes.saturating_add(text.len());
        self.lines.push_back(LogLine {
            stream: stream.to_owned(),
            text,
        });
        self.next_seq = self.next_seq.saturating_add(1);
        self.trim();
    }

    pub fn query(&self, cursor: u64, limit: usize) -> LogPage {
        let start = cursor.max(self.first_seq);
        let offset = start.saturating_sub(self.first_seq) as usize;
        let limit = limit.clamp(1, DEFAULT_PAGE_LIMIT);
        let lines = self
            .lines
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect();
        LogPage {
            lines,
            next_cursor: self.next_seq,
            dropped_before: self.first_seq,
        }
    }

    pub fn snapshot_text(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn trim(&mut self) {
        while self.lines.len() > self.max_lines || self.bytes > self.max_bytes {
            let Some(line) = self.lines.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(line.text.len());
            self.first_seq = self.first_seq.saturating_add(1);
        }
    }
}

fn truncate_utf8(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let mut boundary = max_bytes;
    while !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    text.truncate(boundary);
    text.push_str(" … [line truncated]");
    text
}

pub fn spawn_text_reader<R, F>(
    mut reader: R,
    stream: &'static str,
    on_line: F,
) -> thread::JoinHandle<()>
where
    R: Read + Send + 'static,
    F: Fn(&'static str, String) + Send + Sync + 'static,
{
    let on_line = Arc::new(on_line);
    thread::spawn(move || {
        let mut chunk = [0_u8; 8192];
        let mut line = Vec::with_capacity(256);
        loop {
            let length = match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(length) => length,
                Err(_) => break,
            };
            for byte in &chunk[..length] {
                if *byte == b'\n' || *byte == b'\r' {
                    if !line.is_empty() {
                        let text = String::from_utf8_lossy(&line).to_string();
                        on_line(stream, text);
                        line.clear();
                    }
                    continue;
                }
                line.push(*byte);
                if line.len() >= MAX_LINE_BYTES {
                    let text = String::from_utf8_lossy(&line).to_string();
                    on_line(stream, text);
                    line.clear();
                }
            }
        }
        if !line.is_empty() {
            let text = String::from_utf8_lossy(&line).to_string();
            on_line(stream, text);
        }
    })
}

pub type SharedLogBuffer = Arc<Mutex<LogBuffer>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_buffer_is_bounded_by_lines_and_bytes() {
        let mut logs = LogBuffer::new(3, 1024);
        logs.push("stdout", "one".into());
        logs.push("stdout", "two".into());
        logs.push("stdout", "three".into());
        logs.push("stdout", "four".into());
        let page = logs.query(0, 10);
        assert_eq!(page.dropped_before, 1);
        assert_eq!(
            page.lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            vec!["two", "three", "four"]
        );

        let mut bytes = LogBuffer::new(100, 128 * 1024);
        bytes.push("stdout", "x".repeat(2048));
        assert_eq!(bytes.query(0, 10).lines.len(), 1);
        assert_eq!(bytes.query(0, 10).lines[0].text.len(), 2048);

        let mut oversized = LogBuffer::new(100, 128 * 1024);
        oversized.push("stdout", "x".repeat(200 * 1024));
        assert!(oversized.query(0, 10).lines[0].text.len() <= 64 * 1024 + 32);
    }
}
