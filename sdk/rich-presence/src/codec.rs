//! Discord's local RPC framing: a little-endian u32 opcode, a little-endian
//! u32 length, then that many bytes of JSON.

use serde_json::Value;

pub const HEADER: usize = 8;
/// Far above any real activity; stops a bad client from making us buffer much.
pub const MAX_BODY: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    Handshake = 0,
    Frame = 1,
    Close = 2,
    Ping = 3,
    Pong = 4,
}

impl Opcode {
    pub fn from_u32(value: u32) -> Option<Self> {
        Some(match value {
            0 => Opcode::Handshake,
            1 => Opcode::Frame,
            2 => Opcode::Close,
            3 => Opcode::Ping,
            4 => Opcode::Pong,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CodecError {
    UnknownOpcode(u32),
    TooLarge(usize),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::UnknownOpcode(op) => write!(f, "unknown opcode {op}"),
            CodecError::TooLarge(len) => write!(f, "frame of {len} bytes is too large"),
        }
    }
}

impl std::error::Error for CodecError {}

/// One frame as it came off the wire. The body is kept as bytes so a proxy
/// forwards exactly what it received.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub op: Opcode,
    pub body: Vec<u8>,
}

impl Frame {
    pub fn new(op: Opcode, payload: &Value) -> Self {
        Frame {
            op,
            body: serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER + self.body.len());
        out.extend_from_slice(&(self.op as u32).to_le_bytes());
        out.extend_from_slice(&(self.body.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.body);
        out
    }
}

/// The opcode and body length from a header.
pub fn parse_header(header: [u8; HEADER]) -> Result<(Opcode, usize), CodecError> {
    let op = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let op = Opcode::from_u32(op).ok_or(CodecError::UnknownOpcode(op))?;
    if len > MAX_BODY {
        return Err(CodecError::TooLarge(len));
    }
    Ok((op, len))
}

/// Splits whole frames off the front of `buffer`, leaving any partial one.
pub fn decode(buffer: &mut Vec<u8>) -> Result<Vec<Frame>, CodecError> {
    let mut frames = Vec::new();
    loop {
        if buffer.len() < HEADER {
            return Ok(frames);
        }
        let (op, len) = parse_header(buffer[..HEADER].try_into().unwrap())?;
        if buffer.len() < HEADER + len {
            return Ok(frames);
        }
        let body = buffer[HEADER..HEADER + len].to_vec();
        buffer.drain(..HEADER + len);
        frames.push(Frame { op, body });
    }
}

#[cfg(feature = "receiver")]
mod io {
    use super::*;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

    /// The next frame, or `None` when the other side closed cleanly.
    pub async fn read_frame<R: AsyncRead + Unpin>(
        reader: &mut R,
    ) -> std::io::Result<Option<Frame>> {
        let mut header = [0u8; HEADER];
        match reader.read_exact(&mut header).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        let (op, len) = parse_header(header)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let mut body = vec![0u8; len];
        reader.read_exact(&mut body).await?;
        Ok(Some(Frame { op, body }))
    }

    pub async fn write_frame<W: AsyncWrite + Unpin>(
        writer: &mut W,
        frame: &Frame,
    ) -> std::io::Result<()> {
        writer.write_all(&frame.encode()).await?;
        writer.flush().await
    }
}

#[cfg(feature = "receiver")]
pub use io::{read_frame, write_frame};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_and_waits_for_partial_frames() {
        let a = Frame::new(Opcode::Handshake, &json!({ "v": 1, "client_id": "123" }));
        let b = Frame::new(Opcode::Ping, &json!({}));
        let mut wire = a.encode();
        wire.extend(b.encode());
        let mut buffer = wire[..wire.len() - 1].to_vec();
        let first = decode(&mut buffer).unwrap();
        assert_eq!(first, vec![a.clone()]);
        buffer.push(*wire.last().unwrap());
        assert_eq!(decode(&mut buffer).unwrap(), vec![b]);
        assert!(buffer.is_empty());
        assert_eq!(a.json().unwrap()["client_id"], "123");
    }

    #[test]
    fn header_layout_is_little_endian() {
        let frame = Frame {
            op: Opcode::Frame,
            body: b"{}".to_vec(),
        };
        assert_eq!(frame.encode(), vec![1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
    }

    #[test]
    fn refuses_unknown_opcodes_and_huge_frames() {
        let mut bad = vec![9, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(decode(&mut bad), Err(CodecError::UnknownOpcode(9)));
        let mut huge = vec![1, 0, 0, 0];
        huge.extend(((MAX_BODY + 1) as u32).to_le_bytes());
        assert_eq!(decode(&mut huge), Err(CodecError::TooLarge(MAX_BODY + 1)));
    }
}
