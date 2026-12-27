//! 정해진 대로만 응답하는 가짜 폰으로 연결의 시작과 끝을 확인.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clampcam_core::frame::{kind, read_frame, write_frame, Frame, FLAG_KEYFRAME};
use clampcam_core::identity::Identity;
use clampcam_core::message::*;
use clampcam_core::session::*;

const HELLO: &str = r#"{"protocol":1,"role":"phone","name":"가짜 폰","app":"0","lenses":[]}"#;

fn phone(script: impl FnOnce(TcpStream) + Send + 'static) -> (SocketAddr, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    (addr, thread::spawn(move || script(listener.accept().unwrap().0)))
}

fn connect(addr: SocketAddr) -> Result<Session, ConnectError> {
    let pc = Pc { name: "테스트 PC".into(), identity: Identity::create() };
    Session::connect(Path::Cable(addr), &pc, Duration::from_millis(500))
}

fn say(s: &mut TcpStream, kind: u8, body: &str) {
    write_frame(s, &Frame::new(kind, body.as_bytes().to_vec())).unwrap();
}

fn read_until(s: &mut TcpStream, want: u8) -> Frame {
    loop {
        let f = read_frame(s).unwrap().unwrap();
        if f.kind == want {
            return f;
        }
    }
}

fn video(captured_us: u64, flags: u8) -> Frame {
    let mut payload = captured_us.to_be_bytes().to_vec();
    payload.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    Frame { kind: kind::VIDEO, flags, payload }
}

#[test]
fn closing_before_hello_means_the_app_is_not_open() {
    let (addr, t) = phone(drop);
    assert!(matches!(connect(addr), Err(ConnectError::AppNotOpen)));
    t.join().unwrap();
}

#[test]
fn a_silent_phone_times_out() {
    let (addr, t) = phone(|_s| thread::sleep(Duration::from_millis(800)));
    assert!(matches!(connect(addr), Err(ConnectError::NoAnswer)));
    t.join().unwrap();
}

#[test]
fn other_versions_are_reported_even_if_their_hello_looks_different() {
    let (addr, _t) = phone(|mut s| {
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::HELLO, r#"{"protocol":2,"cameras":{}}"#);
    });
    assert!(matches!(connect(addr), Err(ConnectError::VersionMismatch { phone: Some(2) })));

    let (addr, _t) = phone(|mut s| {
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::ERROR, r#"{"code":"version","message":"2"}"#);
    });
    assert!(matches!(connect(addr), Err(ConnectError::VersionMismatch { phone: None })));
}

#[test]
fn streams_video_and_measures_latency() {
    let (addr, t) = phone(|mut s| {
        let clock = Instant::now() - Duration::from_secs(500);
        let now = move || clock.elapsed().as_micros() as u64;
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::HELLO, HELLO);
        for _ in 0..3 {
            let mut payload = read_until(&mut s, kind::PING).payload;
            payload.extend_from_slice(&now().to_be_bytes());
            write_frame(&mut s, &Frame::new(kind::PONG, payload)).unwrap();
        }
        let start = read_until(&mut s, kind::CONTROL);
        assert!(matches!(serde_json::from_slice(&start.payload).unwrap(), Command::Start(_)));
        say(&mut s, kind::CONTROL, r#"{"t":"new_thing"}"#);
        write_frame(&mut s, &Frame::new(99, vec![1, 2, 3])).unwrap();
        say(&mut s, kind::CONTROL, r#"{"t":"battery","level":82,"charging":true}"#);
        // 40ms 전에 찍은 프레임.
        let captured = now() - 40_000;
        write_frame(&mut s, &video(captured, FLAG_KEYFRAME)).unwrap();
        assert_eq!(read_until(&mut s, kind::ACK).payload, captured.to_be_bytes());
    });
    let session = connect(addr).unwrap();
    assert_eq!(session.phone.name, "가짜 폰");
    thread::sleep(Duration::from_millis(250));
    let start = Start { lens: "back".into(), width: 1280, height: 720, fps: 30, bitrate: 1 };
    session.send(&Command::Start(start)).unwrap();

    let battery = Battery { level: 82, charging: true };
    assert_eq!(session.next(Duration::from_secs(1)), Some(SessionEvent::Battery(battery)));
    let SessionEvent::Video(v) = session.next(Duration::from_secs(1)).unwrap() else { panic!() };
    assert!(v.keyframe);
    assert_eq!(v.data, [0, 0, 0, 1, 0x65]);
    let latency = session.summary().latency_p50_ms.unwrap();
    assert!((39.0..60.0).contains(&latency), "{latency}");
    assert_eq!(session.next(Duration::from_secs(1)), Some(SessionEvent::Closed(CloseReason::Phone)));
    t.join().unwrap();
}

#[test]
fn a_dead_link_is_noticed_without_a_close() {
    let (addr, t) = phone(|mut s| {
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::HELLO, HELLO);
        thread::sleep(SILENCE_LIMIT + Duration::from_secs(1));
    });
    let session = connect(addr).unwrap();
    let began = Instant::now();
    let event = session.next(Duration::from_secs(10)).unwrap();
    assert!(matches!(event, SessionEvent::Closed(CloseReason::Lost(_))), "{event:?}");
    assert!(began.elapsed() < SILENCE_LIMIT + Duration::from_millis(500));
    t.join().unwrap();
}

#[test]
fn dropping_the_session_closes_the_phone_side() {
    let (addr, t) = phone(|mut s| {
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::HELLO, HELLO);
        while let Ok(Some(_)) = read_frame(&mut s) {}
    });
    drop(connect(addr).unwrap());
    t.join().unwrap();
}

/// 응답이 PING 간격보다 늦어도 시계 차이를 구해야 함.
#[test]
fn measures_a_link_slower_than_the_ping_interval() {
    const DELAY: Duration = Duration::from_millis(1300);
    let (addr, _t) = phone(|mut s| {
        read_until(&mut s, kind::HELLO);
        say(&mut s, kind::HELLO, HELLO);
        let (tx, pings) = std::sync::mpsc::channel();
        let mut reader = s.try_clone().unwrap();
        thread::spawn(move || {
            while let Ok(Some(f)) = read_frame(&mut reader) {
                if f.kind == kind::PING && tx.send((Instant::now(), f.payload)).is_err() {
                    break;
                }
            }
        });
        for (at, mut payload) in pings {
            thread::sleep((at + DELAY).saturating_duration_since(Instant::now()));
            payload.extend_from_slice(&1u64.to_be_bytes());
            if write_frame(&mut s, &Frame::new(kind::PONG, payload)).is_err() {
                break;
            }
        }
    });
    let session = connect(addr).unwrap();
    session.next(Duration::from_millis(1700));
    let rtt = session.rtt_ms().expect("왕복 시간을 구하지 못함");
    assert!((1290.0..1600.0).contains(&rtt), "{rtt}ms");
}
