use serde_json::Value;
use std::io::{Read, Write};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

pub struct DapDecoder {
    buffer: Vec<u8>,
    body_length: Option<usize>,
}

impl DapDecoder {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            body_length: None,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Value>, String> {
        self.buffer.extend_from_slice(bytes);
        let mut messages = Vec::new();
        loop {
            if self.body_length.is_none() {
                let Some(end) = self
                    .buffer
                    .windows(4)
                    .position(|window| window == b"\r\n\r\n")
                else {
                    if self.buffer.len() > MAX_HEADER_BYTES {
                        return Err("DAP header 超过大小限制".into());
                    }
                    break;
                };
                if end > MAX_HEADER_BYTES {
                    return Err("DAP header 超过大小限制".into());
                }
                let header =
                    std::str::from_utf8(&self.buffer[..end]).map_err(|_| "DAP header 非 UTF-8")?;
                let mut length = None;
                for name_and_value in header.split("\r\n") {
                    let Some((name, value)) = name_and_value.split_once(':') else {
                        continue;
                    };
                    if name.eq_ignore_ascii_case("Content-Length") {
                        if length.is_some() {
                            return Err("DAP Content-Length 重复".into());
                        }
                        let parsed = value
                            .trim()
                            .parse::<usize>()
                            .map_err(|error| format!("DAP Content-Length 无效：{error}"))?;
                        if parsed > MAX_BODY_BYTES {
                            return Err(format!(
                                "DAP 响应超过 {} MiB 限制",
                                MAX_BODY_BYTES / 1024 / 1024
                            ));
                        }
                        length = Some(parsed);
                    }
                }
                self.body_length = Some(length.ok_or("DAP 缺少 Content-Length")?);
                self.buffer.drain(..end + 4);
            }

            let length = self.body_length.expect("length exists");
            if self.buffer.len() < length {
                break;
            }
            let value = serde_json::from_slice(&self.buffer[..length])
                .map_err(|error| format!("DAP JSON 无效：{error}"))?;
            self.buffer.drain(..length);
            self.body_length = None;
            messages.push(value);
        }
        Ok(messages)
    }
}

pub fn encode(value: &Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(value).map_err(|error| format!("DAP 编码失败：{error}"))?;
    if body.len() > MAX_BODY_BYTES {
        return Err("DAP 请求超过大小限制".into());
    }
    let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    frame.extend(body);
    Ok(frame)
}

pub fn write_message(writer: &mut impl Write, value: &Value) -> Result<(), String> {
    let frame = encode(value)?;
    writer
        .write_all(&frame)
        .and_then(|_| writer.flush())
        .map_err(|error| format!("写入 DAP 失败：{error}"))
}

pub fn read_messages(
    mut reader: impl Read,
    mut on_message: impl FnMut(Value) -> Result<(), String>,
) -> Result<(), String> {
    let mut decoder = DapDecoder::new();
    let mut chunk = [0_u8; 16 * 1024];
    loop {
        let length = reader
            .read(&mut chunk)
            .map_err(|error| format!("读取 DAP 失败：{error}"))?;
        if length == 0 {
            break;
        }
        for message in decoder.push(&chunk[..length])? {
            on_message(message)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_frames_round_trip() {
        let value = serde_json::json!({"seq":1,"type":"request","command":"initialize"});
        let frame = encode(&value).unwrap();
        let mut decoder = DapDecoder::new();
        assert!(decoder.push(&frame[..5]).unwrap().is_empty());
        assert!(decoder.push(&frame[5..frame.len() - 2]).unwrap().is_empty());
        let messages = decoder.push(&frame[frame.len() - 2..]).unwrap();
        assert_eq!(messages, vec![value]);
    }
}
