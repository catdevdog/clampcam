#[cfg(windows)]
mod camera;
#[cfg(not(windows))]
mod camera {
    pub fn run(_: &str, _: &super::Options) -> super::Result<()> {
        Err("가상 카메라는 Windows 11에서만 쓸 수 있습니다.".into())
    }
}

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::{self, Child, ExitCode, Stdio};
use std::time::{Duration, Instant};

use clampcam_core::adb::{Adb, DeviceState, Forward, Problem};
use clampcam_core::message::{Command, Start};
use clampcam_core::session::{CloseReason, ConnectError, Session, SessionEvent};

const HELP: &str = "\
Clampcam: Android 폰을 PC 카메라로 사용

사용법:
  clampcam install          카메라를 Windows에 등록 (한 번만, 관리자 권한 필요)
  clampcam camera [옵션]    폰을 카메라로 사용. Zoom, OBS 등에서 Clampcam 선택
  clampcam uninstall        등록 해제
  clampcam devices          연결된 폰 목록
  clampcam view [옵션]      ffplay 창으로 보기
  clampcam receive [옵션]   수신 상태만 표시하거나 저장

옵션:
  --serial <번호>     사용할 폰 (여러 대일 때)
  --addr <주소:포트>  adb 없이 직접 접속 (테스트용)
  --lens <번호>       기본값: 첫 번째 렌즈
  --size <가로x세로>  기본값: 1920x1080
  --fps <숫자>        기본값: 30
  --bitrate <Mbps>    기본값: 8
  --out <파일|->      receive 전용. 받은 H.264를 저장하거나 표준 출력으로 내보냄
  --seconds <숫자>    지정한 시간이 지나면 종료
";

/// 다시 연결해도 나아지지 않는 문제.
#[derive(Debug)]
struct Fatal(String);

impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for Fatal {}

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    serial: Option<String>,
    addr: Option<SocketAddr>,
    lens: Option<String>,
    size: (u32, u32),
    fps: u32,
    mbps: f32,
    out: Option<String>,
    seconds: Option<u64>,
}

impl Options {
    /// 지금부터 세어 끝낼 시각.
    fn deadline(&self) -> Option<Instant> {
        self.seconds.map(|s| Instant::now() + Duration::from_secs(s))
    }
}

fn passed(deadline: Option<Instant>) -> bool {
    deadline.is_some_and(|t| Instant::now() >= t)
}

enum Event<'a> {
    /// H.264.
    Data(&'a [u8]),
    /// 1초마다.
    Tick(&'a Session),
}

/// 송출이 정상으로 끝난 까닭.
enum End {
    /// 정한 시간이 지났거나, 받는 쪽이 그만둠.
    Done,
    Phone,
    /// 사용자가 폰에서 송출을 중지함.
    Stopped,
}

/// 영상을 보여 주는 ffplay. 끝나면 창도 닫음.
struct Player(Child);

impl Player {
    fn open(fps: u32, title: &str) -> Result<Player> {
        // H.264에는 시간 정보가 없어, 실제보다 빠르다고 알려야 받는 즉시 표시함.
        let rate = (fps * 2).to_string();
        let child = process::Command::new("ffplay")
            .args(["-hide_banner", "-loglevel", "error", "-fflags", "nobuffer", "-flags", "low_delay"])
            .args(["-probesize", "32", "-sync", "video", "-framerate", &rate, "-window_title", title])
            .args(["-f", "h264", "-i", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => "ffplay를 찾을 수 없습니다.\nFFmpeg를 설치하세요.".into(),
                _ => format!("ffplay를 실행할 수 없습니다: {e}"),
            })?;
        Ok(Player(child))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            if let Some(p) = e.downcast_ref::<Problem>() {
                eprintln!("{}", p.action());
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    use lexopt::prelude::*;
    let mut args = lexopt::Parser::from_env();
    let mut command = None;
    let mut o = Options {
        serial: None,
        addr: None,
        lens: None,
        size: (1920, 1080),
        fps: 30,
        mbps: 8.0,
        out: None,
        seconds: None,
    };
    while let Some(arg) = args.next()? {
        match arg {
            Long("help") | Short('h') => {
                print!("{HELP}");
                return Ok(());
            }
            Long("version") => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Long("serial") => o.serial = Some(args.value()?.string()?),
            Long("addr") => o.addr = Some(args.value()?.parse()?),
            Long("lens") => o.lens = Some(args.value()?.string()?),
            Long("size") => o.size = args.value()?.parse_with(parse_size)?,
            Long("fps") => o.fps = args.value()?.parse()?,
            Long("bitrate") => o.mbps = args.value()?.parse()?,
            Long("out") => o.out = Some(args.value()?.string()?),
            Long("seconds") => o.seconds = Some(args.value()?.parse()?),
            Value(v) if command.is_none() => command = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    match command.as_deref() {
        Some("devices") => devices(),
        Some("receive") => receive(&o, false),
        Some("view") => receive(&o, true),
        Some(c @ ("install" | "camera" | "uninstall")) => camera::run(c, &o),
        Some(other) => Err(format!("모르는 명령입니다: {other}\n\n{HELP}").into()),
        None => {
            print!("{HELP}");
            Ok(())
        }
    }
}

fn parse_size(s: &str) -> std::result::Result<(u32, u32), String> {
    s.split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .ok_or_else(|| "1920x1080 형식으로 입력하세요".into())
}

fn devices() -> Result<()> {
    let list = Adb::find()?.devices()?;
    if list.is_empty() {
        return Err(Problem::NoDevice.into());
    }
    for d in list {
        let state = match &d.state {
            DeviceState::Ready => "사용 가능",
            DeviceState::Unauthorized => "폰에서 허용 필요",
            DeviceState::Offline => "응답 없음",
            DeviceState::NoPermission => "USB 권한 없음",
            DeviceState::Other(s) => s,
        };
        println!("{}\t{}\t{state}", d.serial, d.label());
    }
    Ok(())
}

fn receive(o: &Options, view: bool) -> Result<()> {
    let link = open(o, true)?;
    let mut player = view.then(|| Player::open(o.fps, &link.session.phone.name)).transpose()?;
    let mut out: Option<Box<dyn Write + '_>> = match (&mut player, o.out.as_deref()) {
        (Some(p), _) => p.0.stdin.take().map(|s| Box::new(s) as _),
        (None, Some("-")) => Some(Box::new(io::stdout().lock())),
        (None, Some(path)) => Some(Box::new(File::create(path)?)),
        (None, None) => None,
    };
    let end = stream(&link.session, o, o.deadline(), |event| {
        match (event, &mut out) {
            (Event::Data(data), Some(out)) => match out.write_all(data).and_then(|()| out.flush()) {
                // 재생 창을 닫은 경우.
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(false),
                other => other?,
            },
            (Event::Data(_), None) => {}
            (Event::Tick(session), _) => print_summary(session),
        }
        Ok(true)
    })?;
    match end {
        End::Done => {}
        End::Phone => eprintln!("폰이 연결을 닫았습니다."),
        End::Stopped => eprintln!("폰에서 송출을 중지했습니다."),
    }
    Ok(())
}

struct Link {
    session: Session,
    /// 연결하는 동안 유지해야 함.
    _forward: Option<Forward>,
}

/// `open_app`이면 폰에서 앱이 닫혀 있을 때 직접 엶.
fn open(o: &Options, open_app: bool) -> Result<Link> {
    let (session, forward) = match o.addr {
        Some(addr) => (connect(addr)?, None),
        None => {
            let adb = Adb::find()?;
            let device = adb.choose(o.serial.as_deref())?;
            let forward = adb.forward(&device.serial)?;
            let session = match connect(forward.addr()) {
                Err(ConnectError::AppNotOpen) if open_app => {
                    eprintln!("{}에서 Clampcam을 여는 중", device.label());
                    adb.open_app(&device.serial)?;
                    retry(forward.addr(), Duration::from_secs(8))?
                }
                other => other?,
            };
            (session, Some(forward))
        }
    };
    eprintln!("{}에 연결됨 (앱 {})", session.phone.name, session.phone.app);
    Ok(Link { session, _forward: forward })
}

fn connect(addr: SocketAddr) -> std::result::Result<Session, ConnectError> {
    Session::connect(addr, &pc_name(), Duration::from_secs(3))
}

fn retry(addr: SocketAddr, limit: Duration) -> std::result::Result<Session, ConnectError> {
    let until = Instant::now() + limit;
    loop {
        match connect(addr) {
            Err(ConnectError::AppNotOpen) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(250))
            }
            other => return other,
        }
    }
}

fn pc_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PC".into())
}

/// 송출을 시작하고 받은 것을 `sink`에 넘김. `sink`가 `false`를 돌려주면 끝냄.
fn stream(
    session: &Session,
    o: &Options,
    deadline: Option<Instant>,
    mut sink: impl FnMut(Event) -> Result<bool>,
) -> Result<End> {
    let lenses = &session.phone.lenses;
    let lens = match &o.lens {
        Some(id) => lenses.iter().find(|l| &l.id == id),
        None => lenses.first(),
    }
    .ok_or_else(|| {
        let ids: Vec<_> = lenses.iter().map(|l| l.id.as_str()).collect();
        Fatal(format!("사용할 수 있는 렌즈: {}", ids.join(", ")))
    })?;
    session.send(&Command::Start(Start {
        lens: lens.id.clone(),
        width: o.size.0,
        height: o.size.1,
        fps: o.fps,
        bitrate: (o.mbps * 1e6) as u32,
    }))?;

    let mut tick = Instant::now();
    loop {
        if passed(deadline) {
            session.send(&Command::Stop)?;
            return Ok(End::Done);
        }
        let go_on = match session.next(Duration::from_millis(200)) {
            Some(SessionEvent::Video(v)) => sink(Event::Data(&v.data))?,
            Some(SessionEvent::VideoConfig(c)) => sink(Event::Data(&c))?,
            Some(SessionEvent::State(s)) => match (s.streaming, s.reason) {
                (true, _) => {
                    eprintln!("송출 중: {}×{}, {}fps", s.width, s.height, s.fps);
                    true
                }
                (false, Some(r)) if r == "stopped_on_phone" => return Ok(End::Stopped),
                (false, Some(r)) => return Err(stop_reason(&r).into()),
                (false, None) => true,
            },
            Some(SessionEvent::Closed(CloseReason::Local | CloseReason::Phone)) => return Ok(End::Phone),
            Some(SessionEvent::Closed(CloseReason::Lost(why))) => {
                return Err(format!("연결이 끊겼습니다: {why}").into())
            }
            Some(SessionEvent::Closed(CloseReason::PhoneError(e))) => return Err(e.message.into()),
            None => true,
        };
        if !go_on {
            return Ok(End::Done);
        }
        if tick.elapsed() >= Duration::from_secs(1) {
            tick = Instant::now();
            sink(Event::Tick(session))?;
        }
    }
}

fn print_summary(session: &Session) {
    let s = session.summary();
    let ms = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.0}ms"));
    eprintln!(
        "{:>6}프레임  {:4.1}fps  {:4.1}Mbps  촬영→PC p50 {} p95 {}  왕복 {}",
        s.frames,
        s.fps,
        s.mbps,
        ms(s.latency_p50_ms),
        ms(s.latency_p95_ms),
        session.rtt_ms().map_or("-".into(), |v| format!("{v:.1}ms")),
    );
}

fn stop_reason(code: &str) -> String {
    match code {
        "camera_in_use" => "다른 앱이 폰 카메라를 사용 중입니다. 그 앱을 닫으세요.".into(),
        "permission" => "폰에서 카메라 권한을 허용하세요.".into(),
        "camera_error" => "폰 카메라를 열 수 없습니다. 폰 앱을 다시 여세요.".into(),
        other => format!("송출이 중지되었습니다: {other}"),
    }
}
