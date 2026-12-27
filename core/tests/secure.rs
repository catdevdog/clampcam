//! 네트워크 연결이 등록한 폰만 믿는지 확인. 폰 쪽은 rustls 서버로 흉내 냄.

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use clampcam_core::frame::{kind, read_frame, write_frame, Frame};
use clampcam_core::identity::{Id, Identity, Phone, Store};
use clampcam_core::link::{Links, Route, Ways};
use clampcam_core::pair::PairingCode;
use clampcam_core::session::*;
use rcgen::{CertificateParams, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// 상대가 누구인지는 확인하지 않는 폰.
fn phone(hello: impl Fn(Id) -> String + Send + 'static) -> (SocketAddr, Id) {
    let key = KeyPair::generate().unwrap();
    let certificate = CertificateParams::new(vec!["phone".into()]).unwrap().self_signed(&key).unwrap();
    let id = Id::of(certificate.der());
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(certificate.der().to_vec())],
            PrivateKeyDer::try_from(key.serialize_der()).unwrap(),
        )
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let tls = ServerConnection::new(config.clone()).unwrap();
            let mut stream = StreamOwned::new(tls, socket.unwrap());
            let _ = serve(&mut stream, || hello(id));
        }
    });
    (addr, id)
}

fn serve(stream: &mut (impl io::Read + io::Write), hello: impl FnOnce() -> String) -> io::Result<()> {
    let other = |e| io::Error::other(format!("{e}"));
    read_frame(stream).map_err(other)?;
    write_frame(stream, &Frame::new(kind::HELLO, hello().into_bytes())).map_err(other)?;
    let mut sent = 0u8;
    while let Some(frame) = read_frame(stream).map_err(other)? {
        if frame.kind == kind::PING {
            let mut payload = frame.payload;
            payload.extend_from_slice(&[0; 8]);
            write_frame(stream, &Frame::new(kind::PONG, payload)).map_err(other)?;
            // TLS 레코드 여러 개에 걸친 큰 프레임.
            let mut video = vec![0; 8];
            video.resize(100_000, sent);
            sent += 1;
            write_frame(stream, &Frame::new(kind::VIDEO, video)).map_err(other)?;
        }
    }
    Ok(())
}

fn plain_hello(_: Id) -> String {
    r#"{"protocol":1,"role":"phone","name":"폰","app":"0","lenses":[]}"#.into()
}

fn pc() -> Pc {
    Pc { name: "PC".into(), identity: Identity::create() }
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn large_frames_arrive_whole() {
    let (addr, id) = phone(plain_hello);
    let session = Session::connect(Path::Network(addr, id), &pc(), SECOND).unwrap();
    assert_eq!(session.phone.id, Some(id));
    for n in 0..5 {
        let Some(SessionEvent::Video(v)) = session.next(2 * SECOND) else { panic!() };
        assert_eq!(v.data.len(), 100_000 - 8);
        assert!(v.data.iter().all(|b| *b == n));
    }
}

#[test]
fn a_different_phone_at_the_address_is_refused() {
    let (addr, _) = phone(|_| panic!("다른 폰과는 말하지 않아야 함"));
    let result = Session::connect(Path::Network(addr, Id([1; 32])), &pc(), SECOND);
    assert!(matches!(result, Err(ConnectError::WrongPhone)), "{:?}", result.err());
}

#[test]
fn a_closed_app_is_reported_quickly() {
    let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let began = Instant::now();
    let result = Session::connect(Path::Network(addr, Id([1; 32])), &pc(), 3 * SECOND);
    // Windows는 거부된 접속을 몇 번 더 시도함.
    assert!(matches!(result, Err(ConnectError::AppNotOpen | ConnectError::NoAnswer)), "{:?}", result.err());
    assert!(began.elapsed() < 4 * SECOND);
}

#[test]
fn only_a_phone_that_saw_the_code_is_registered() {
    let pc = pc();
    let code = PairingCode::new(pc.identity.id);
    let (addr, _) = phone(plain_hello);
    assert_eq!(pair(&pc, addr, &code, SECOND).unwrap(), None);
    let (addr, _) = phone(|_| {
        format!(r#"{{"protocol":1,"role":"phone","name":"폰","app":"0","lenses":[],"proof":"{}"}}"#, "00".repeat(32))
    });
    assert_eq!(pair(&pc, addr, &code, SECOND).unwrap(), None);
}

#[test]
fn remembers_this_pc_and_its_phones() {
    let dir = std::env::temp_dir().join(format!("clampcam-test-{}", std::process::id()));
    let store = Store::at(&dir);
    assert_eq!(store.phones().unwrap(), []);
    assert_eq!(store.identity().unwrap().id, store.identity().unwrap().id);

    let phone = |n: u8| Phone { id: Id([n; 32]), name: format!("폰 {n}"), addr: None };
    store.remember(phone(1)).unwrap();
    store.remember(phone(2)).unwrap();
    store.remember(Phone { addr: Some(([10, 0, 0, 1], 5).into()), ..phone(1) }).unwrap();
    let phones = store.phones().unwrap();
    assert_eq!(phones.iter().map(|p| p.id.0[0]).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(phones[0].addr, Some(([10, 0, 0, 1], 5).into()));
    store.forget(Id([1; 32])).unwrap();
    assert_eq!(store.phones().unwrap(), [phone(2)]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.join("identity.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// 첫 접속에는 답하지 않는 폰. 폰이 바쁘거나 Wi-Fi가 잠깐 나쁠 때.
#[test]
fn retries_soon_after_an_unanswered_connection() {
    let (real, id) = phone(plain_hello);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        let mut sockets = listener.incoming().map(Result::unwrap);
        let _silent = sockets.next();
        for pc in sockets {
            let phone = TcpStream::connect(real).unwrap();
            for (mut from, mut to) in [(pc.try_clone().unwrap(), phone.try_clone().unwrap()), (phone, pc)] {
                thread::spawn(move || io::copy(&mut from, &mut to));
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("clampcam-retry-{}", std::process::id()));
    let store = Store::at(&dir);
    store.remember(Phone { id, name: "폰".into(), addr: Some(addr) }).unwrap();
    let links = Links::new(store, Arc::new(pc()), Ways { usb: false, ..Ways::default() }).unwrap();
    let start = Instant::now();
    let link = links.open(false, |_| {});
    let took = start.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(link.map_err(|e| e.to_string()).unwrap().route, Route::Wifi);
    assert!(took < SECOND * 2, "{took:?}");
}
