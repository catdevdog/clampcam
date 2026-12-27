//! 폰과의 연결 하나.

use std::fmt;
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use rustls::{CertificateError, Error as TlsError};

use crate::frame::{kind, read_frame, split_u64, write_frame, Frame, FrameError};
use crate::identity::{Id, Identity, Phone};
use crate::message::{Battery, Command, ErrorMessage, Event, PcHello, PhoneHello, State};
use crate::pair::PairingCode;
use crate::stats::{ClockOffset, Summary, VideoStats};
use crate::stream::{tls_error, Stream};
use crate::PROTOCOL_VERSION;

/// 이 시간 동안 아무것도 받지 못하면 끊긴 것으로 처리.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(3);
const PING_INTERVAL: Duration = Duration::from_secs(1);
/// 소비가 느리면 읽기를 멈춰 폰의 송신 규칙(프레임 버리기)이 작동하게 함.
const EVENT_BUFFER: usize = 2;

#[derive(Debug)]
pub enum ConnectError {
    /// 접속이 거부되거나 직후에 닫힘. 폰 앱이 열려 있지 않다는 뜻.
    AppNotOpen,
    /// 폰이 이 PC를 모름.
    NotRegistered,
    /// 그 주소에 다른 폰이 있음.
    WrongPhone,
    /// 폰이 다른 PC에 연결되어 있음.
    Busy,
    /// 폰이 응답하지 않음.
    NoAnswer,
    VersionMismatch { phone: Option<u32> },
    /// 폰이 거절함.
    Rejected(ErrorMessage),
    BadData(String),
    Io(io::Error),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::AppNotOpen => write!(f, "폰에서 Clampcam이 열려 있지 않습니다."),
            ConnectError::NotRegistered => write!(f, "폰에 이 PC가 등록되어 있지 않습니다."),
            ConnectError::WrongPhone => write!(f, "그 주소에 있는 것은 등록한 폰이 아닙니다."),
            ConnectError::Busy => write!(f, "폰이 다른 PC에 연결되어 있습니다."),
            ConnectError::NoAnswer => write!(f, "폰이 응답하지 않습니다."),
            ConnectError::VersionMismatch { .. } => {
                write!(f, "폰 앱과 PC 앱의 버전이 맞지 않습니다. 둘 다 업데이트하세요.")
            }
            ConnectError::Rejected(e) => write!(f, "폰이 연결을 거절했습니다: {}", e.message),
            ConnectError::BadData(e) => write!(f, "폰이 보낸 데이터를 읽을 수 없습니다: {e}"),
            ConnectError::Io(e) => write!(f, "연결 오류: {e}"),
        }
    }
}

impl std::error::Error for ConnectError {}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoPacket {
    pub captured_us: u64,
    pub keyframe: bool,
    /// Annex B 액세스 유닛.
    pub data: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub enum SessionEvent {
    State(State),
    Battery(Battery),
    /// SPS와 PPS.
    VideoConfig(Vec<u8>),
    Video(VideoPacket),
    /// 마지막 이벤트. 이후에는 아무것도 오지 않음.
    Closed(CloseReason),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CloseReason {
    /// PC가 닫음.
    Local,
    /// 폰이 정상적으로 닫음.
    Phone,
    /// 케이블 분리, 네트워크 단절 등.
    Lost(String),
    PhoneError(ErrorMessage),
}

#[derive(Default)]
struct Measurements {
    clock: ClockOffset,
    video: VideoStats,
}

struct Shared {
    writer: Mutex<Stream>,
    /// 쓰기 잠금 없이 끊을 때 씀.
    stream: Stream,
    measure: Mutex<Measurements>,
    closing: AtomicBool,
    start: Instant,
}

impl Shared {
    fn now_us(&self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }

    fn send(&self, frame: &Frame) -> Result<(), FrameError> {
        write_frame(&mut *self.writer.lock().unwrap(), frame)
    }

    fn command(&self, command: &Command) -> Result<(), FrameError> {
        let body = serde_json::to_vec(command).expect("명령은 항상 JSON으로 바뀜");
        self.send(&Frame::new(kind::CONTROL, body))
    }
}

/// 폰까지 가는 길.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// `adb`가 이미 폰의 허락을 받은 케이블 연결.
    Cable(SocketAddr),
    /// 같은 네트워크. 등록한 폰인지 확인함.
    Network(SocketAddr, Id),
}

/// 폰에 알리는 이 PC의 정보.
pub struct Pc {
    pub name: String,
    pub identity: Identity,
}

impl Pc {
    fn hello(&self, pair: bool) -> PcHello {
        PcHello {
            protocol: PROTOCOL_VERSION,
            role: "pc".into(),
            name: self.name.clone(),
            app: env!("CARGO_PKG_VERSION").into(),
            id: Some(self.identity.id),
            pair,
        }
    }
}

/// QR 코드를 본 폰이면 등록할 정보를 돌려줌. 아직 안 봤으면 `None`.
pub fn pair(pc: &Pc, addr: SocketAddr, code: &PairingCode, timeout: Duration) -> Result<Option<Phone>, ConnectError> {
    let socket = dial(addr, timeout)?;
    let (mut stream, id) = Stream::secure(socket, &pc.identity, None).map_err(secure_error)?;
    let phone = match handshake(&mut stream, &pc.hello(true), true) {
        Err(ConnectError::NotRegistered) => return Ok(None),
        other => other?,
    };
    stream.close();
    let seen = phone.proof.is_some_and(|proof| code.verify(id, &proof));
    Ok(seen.then_some(Phone { id, name: phone.name, addr: Some(addr) }))
}

/// 다른 스레드에서 명령만 보낼 때 씀. 연결을 유지하지는 않음.
#[derive(Clone)]
pub struct Sender(Weak<Shared>);

impl Sender {
    pub fn send(&self, command: &Command) -> Result<(), FrameError> {
        match self.0.upgrade() {
            Some(shared) => shared.command(command),
            None => Err(FrameError::Io(io::ErrorKind::NotConnected.into())),
        }
    }
}

pub struct Session {
    pub phone: PhoneHello,
    pub path: Path,
    shared: Arc<Shared>,
    events: Receiver<SessionEvent>,
}

impl Session {
    pub fn connect(path: Path, pc: &Pc, timeout: Duration) -> Result<Session, ConnectError> {
        let (mut stream, secure) = match path {
            Path::Cable(addr) => (Stream::plain(dial(addr, timeout)?), false),
            Path::Network(addr, id) => {
                (Stream::secure(dial(addr, timeout)?, &pc.identity, Some(id)).map_err(secure_error)?.0, true)
            }
        };
        let mut phone = handshake(&mut stream, &pc.hello(false), secure)?;
        if let Path::Network(_, id) = path {
            // 폰이 적어 보낸 값보다 연결에서 직접 확인한 값을 믿음.
            phone.id = Some(id);
        }

        stream.socket().set_read_timeout(Some(SILENCE_LIMIT)).map_err(ConnectError::Io)?;
        let reader = stream.clone();
        let shared = Arc::new(Shared {
            writer: Mutex::new(stream.clone()),
            stream,
            measure: Mutex::default(),
            closing: AtomicBool::new(false),
            start: Instant::now(),
        });
        let (tx, events) = sync_channel(EVENT_BUFFER);
        thread::spawn({
            let shared = shared.clone();
            move || read_loop(reader, &shared, &tx)
        });
        thread::spawn({
            let shared = Arc::downgrade(&shared);
            move || {
                let mut count = 0;
                while let Some(s) = shared.upgrade() {
                    if s.closing.load(Ordering::Relaxed) || !ping(&s) {
                        break;
                    }
                    drop(s);
                    count += 1;
                    // 시계 차이를 빨리 구하려고 처음 몇 번은 자주 보냄.
                    thread::sleep(if count < 5 { Duration::from_millis(50) } else { PING_INTERVAL });
                }
            }
        });
        Ok(Session { phone, path, shared, events })
    }

    pub fn send(&self, command: &Command) -> Result<(), FrameError> {
        self.shared.command(command)
    }

    pub fn sender(&self) -> Sender {
        Sender(Arc::downgrade(&self.shared))
    }

    /// 다음 이벤트. 시간이 지나면 `None`.
    ///
    /// 영상은 여기서 꺼낼 때 ACK를 보냄. 소비가 느리면 폰이 전송량을 줄임.
    pub fn next(&self, timeout: Duration) -> Option<SessionEvent> {
        match self.events.recv_timeout(timeout) {
            Ok(e) => {
                if let SessionEvent::Video(v) = &e {
                    // 실패하면 읽기 스레드가 곧 Closed를 보냄.
                    let _ = self.shared.send(&Frame::new(kind::ACK, v.captured_us.to_be_bytes().to_vec()));
                }
                Some(e)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(SessionEvent::Closed(CloseReason::Local)),
        }
    }

    pub fn summary(&self) -> Summary {
        let now = self.shared.now_us();
        self.shared.measure.lock().unwrap().video.summary(now)
    }

    pub fn rtt_ms(&self) -> Option<f32> {
        let m = self.shared.measure.lock().unwrap();
        m.clock.rtt_us().map(|us| us as f32 / 1000.0)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        self.shared.stream.close();
    }
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

fn is_closed(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(e.kind(), ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof)
}

fn dial(addr: SocketAddr, timeout: Duration) -> Result<TcpStream, ConnectError> {
    let socket = TcpStream::connect_timeout(&addr, timeout).map_err(|e| match e.kind() {
        io::ErrorKind::ConnectionRefused => ConnectError::AppNotOpen,
        _ if is_timeout(&e) => ConnectError::NoAnswer,
        _ => ConnectError::Io(e),
    })?;
    let ready = || {
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(SILENCE_LIMIT))
    };
    ready().map_err(ConnectError::Io)?;
    Ok(socket)
}

/// TLS로 서로 확인하는 동안 생긴 오류.
fn secure_error(e: io::Error) -> ConnectError {
    match tls_error(&e) {
        Some(TlsError::InvalidCertificate(CertificateError::ApplicationVerificationFailure)) => ConnectError::WrongPhone,
        Some(TlsError::AlertReceived(_)) => ConnectError::NotRegistered,
        Some(e) => ConnectError::BadData(e.to_string()),
        None if is_timeout(&e) => ConnectError::NoAnswer,
        None if is_closed(&e) => ConnectError::NotRegistered,
        None => ConnectError::Io(e),
    }
}

fn handshake(stream: &mut Stream, hello: &PcHello, secure: bool) -> Result<PhoneHello, ConnectError> {
    // TLS 1.3에서는 폰이 이 PC를 거부했는지를 첫 대답에서야 알 수 있음.
    let closed = || if secure { ConnectError::NotRegistered } else { ConnectError::AppNotOpen };
    let to_error = |e: FrameError| match e {
        FrameError::Io(e) if is_timeout(&e) => ConnectError::NoAnswer,
        FrameError::Io(e) if is_closed(&e) => closed(),
        FrameError::Io(e) if secure => secure_error(e),
        FrameError::Io(e) => ConnectError::Io(e),
        e => ConnectError::BadData(e.to_string()),
    };
    let body = serde_json::to_vec(hello).expect("HELLO는 항상 JSON으로 바뀜");
    write_frame(stream, &Frame::new(kind::HELLO, body)).map_err(to_error)?;

    loop {
        let frame = read_frame(stream).map_err(to_error)?.ok_or_else(closed)?;
        match frame.kind {
            kind::HELLO => {
                // 다른 버전은 나머지 필드가 다를 수 있으므로 버전부터 확인.
                let json: serde_json::Value = serde_json::from_slice(&frame.payload)
                    .map_err(|e| ConnectError::BadData(e.to_string()))?;
                let version = json["protocol"].as_u64().map(|v| v as u32);
                if version != Some(PROTOCOL_VERSION) {
                    return Err(ConnectError::VersionMismatch { phone: version });
                }
                return serde_json::from_value(json).map_err(|e| ConnectError::BadData(e.to_string()));
            }
            kind::ERROR => {
                let e: ErrorMessage = serde_json::from_slice(&frame.payload)
                    .map_err(|e| ConnectError::BadData(e.to_string()))?;
                return Err(match e.code.as_str() {
                    "version" => ConnectError::VersionMismatch { phone: None },
                    "busy" => ConnectError::Busy,
                    _ => ConnectError::Rejected(e),
                });
            }
            _ => {}
        }
    }
}

/// 보낼 수 없으면 `false`.
///
/// 보낸 시각을 그대로 돌려받으므로, 응답이 여러 개 밀려도 각각 왕복 시간을 구할 수 있음.
fn ping(shared: &Shared) -> bool {
    shared.send(&Frame::new(kind::PING, shared.now_us().to_be_bytes().to_vec())).is_ok()
}

fn read_loop(mut stream: Stream, shared: &Shared, tx: &SyncSender<SessionEvent>) {
    let reason = loop {
        let frame = match read_frame(&mut stream) {
            Ok(Some(f)) => f,
            _ if shared.closing.load(Ordering::Relaxed) => break CloseReason::Local,
            Ok(None) => break CloseReason::Phone,
            Err(FrameError::Io(e)) if is_timeout(&e) => {
                break CloseReason::Lost("3초 동안 응답 없음".into())
            }
            Err(e) => break CloseReason::Lost(e.to_string()),
        };
        let event = match handle(frame, shared) {
            Ok(Some(event)) => event,
            Ok(None) => continue,
            Err(reason) => break reason,
        };
        if tx.send(event).is_err() {
            break CloseReason::Local;
        }
    };
    shared.closing.store(true, Ordering::Relaxed);
    stream.close();
    let _ = tx.send(SessionEvent::Closed(reason));
}

fn handle(frame: Frame, shared: &Shared) -> Result<Option<SessionEvent>, CloseReason> {
    let bad = |what: &str| CloseReason::Lost(format!("잘못된 {what} 프레임"));
    match frame.kind {
        kind::VIDEO => {
            let keyframe = frame.is_keyframe();
            let (captured_us, data) = split_u64(&frame.payload).ok_or_else(|| bad("VIDEO"))?;
            let now = shared.now_us();
            let mut m = shared.measure.lock().unwrap();
            let latency = m.clock.to_pc(captured_us).map(|at| now as i64 - at);
            m.video.add(now, frame.payload.len(), latency);
            Ok(Some(SessionEvent::Video(VideoPacket { captured_us, keyframe, data: data.to_vec() })))
        }
        kind::VIDEO_CONFIG => Ok(Some(SessionEvent::VideoConfig(frame.payload))),
        kind::PONG => {
            let now = shared.now_us();
            let (sent, rest) = split_u64(&frame.payload).ok_or_else(|| bad("PONG"))?;
            let (phone, _) = split_u64(rest).ok_or_else(|| bad("PONG"))?;
            // 보낸 적 없는 값은 무시.
            if sent <= now {
                shared.measure.lock().unwrap().clock.add(sent, now, phone);
            }
            Ok(None)
        }
        // 새 버전 폰이 모르는 메시지를 보내도 연결을 유지.
        kind::CONTROL => Ok(match serde_json::from_slice(&frame.payload) {
            Ok(Event::State(s)) => Some(SessionEvent::State(s)),
            Ok(Event::Battery(b)) => Some(SessionEvent::Battery(b)),
            Err(_) => None,
        }),
        kind::ERROR => Err(match serde_json::from_slice(&frame.payload) {
            Ok(e) => CloseReason::PhoneError(e),
            Err(_) => bad("ERROR"),
        }),
        _ => Ok(None),
    }
}
