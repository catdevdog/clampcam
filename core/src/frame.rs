//! 프레임 읽기와 쓰기. 형식은 `protocol/PROTOCOL.md` 참고.

use std::fmt;
use std::io::{self, Read, Write};

pub const HEADER_LEN: usize = 8;
pub const MAX_VIDEO_LEN: usize = 8 * 1024 * 1024;
pub const MAX_OTHER_LEN: usize = 64 * 1024;
pub const FLAG_KEYFRAME: u8 = 1;

pub mod kind {
    pub const HELLO: u8 = 1;
    pub const CONTROL: u8 = 2;
    pub const VIDEO_CONFIG: u8 = 3;
    pub const VIDEO: u8 = 4;
    pub const PING: u8 = 5;
    pub const PONG: u8 = 6;
    pub const ERROR: u8 = 7;
    pub const ACK: u8 = 8;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub flags: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
pub enum FrameError {
    Io(io::Error),
    TooLong { kind: u8, len: usize },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Io(e) => write!(f, "{e}"),
            FrameError::TooLong { kind, len } => {
                write!(f, "프레임이 너무 큼 (종류 {kind}, {len}바이트)")
            }
        }
    }
}

impl std::error::Error for FrameError {}

impl From<io::Error> for FrameError {
    fn from(e: io::Error) -> Self {
        FrameError::Io(e)
    }
}

impl Frame {
    pub fn new(kind: u8, payload: Vec<u8>) -> Self {
        Frame { kind, flags: 0, payload }
    }

    pub fn is_keyframe(&self) -> bool {
        self.flags & FLAG_KEYFRAME != 0
    }
}

fn limit(kind: u8) -> usize {
    if kind == kind::VIDEO {
        MAX_VIDEO_LEN
    } else {
        MAX_OTHER_LEN
    }
}

/// 헤더와 본문을 한 번에 씀. 작은 조각으로 나뉘어 전송되지 않게 함.
pub fn write_frame(w: &mut impl Write, frame: &Frame) -> Result<(), FrameError> {
    let len = frame.payload.len();
    if len > limit(frame.kind) {
        return Err(FrameError::TooLong { kind: frame.kind, len });
    }
    let mut buf = Vec::with_capacity(HEADER_LEN + len);
    buf.extend_from_slice(&[frame.kind, frame.flags, 0, 0]);
    buf.extend_from_slice(&(len as u32).to_be_bytes());
    buf.extend_from_slice(&frame.payload);
    w.write_all(&buf)?;
    Ok(())
}

/// 다음 프레임을 읽음. 프레임 경계에서 연결이 닫히면 `None`.
pub fn read_frame(r: &mut impl Read) -> Result<Option<Frame>, FrameError> {
    let mut header = [0u8; HEADER_LEN];
    let mut got = 0;
    while got < HEADER_LEN {
        match r.read(&mut header[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    let (kind, flags) = (header[0], header[1]);
    let len = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > limit(kind) {
        return Err(FrameError::TooLong { kind, len });
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok(Some(Frame { kind, flags, payload }))
}

/// 본문 앞쪽의 u64 하나를 떼어 냄.
pub fn split_u64(payload: &[u8]) -> Option<(u64, &[u8])> {
    let (head, rest) = payload.split_first_chunk::<8>()?;
    Some((u64::from_be_bytes(*head), rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_close_is_none_but_cut_header_is_error() {
        assert!(read_frame(&mut &[][..]).unwrap().is_none());
        assert!(read_frame(&mut &[1u8, 0, 0][..]).is_err());
    }

    #[test]
    fn cut_payload_is_error() {
        let bytes = [2u8, 0, 0, 0, 0, 0, 0, 5, b'{'];
        assert!(read_frame(&mut &bytes[..]).is_err());
    }

    #[test]
    fn oversized_length_is_rejected_before_allocating() {
        let bytes = [2u8, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(matches!(
            read_frame(&mut &bytes[..]),
            Err(FrameError::TooLong { kind: 2, .. })
        ));
        let big = Frame::new(kind::CONTROL, vec![0; MAX_OTHER_LEN + 1]);
        assert!(write_frame(&mut Vec::new(), &big).is_err());
    }
}
