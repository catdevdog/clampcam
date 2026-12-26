//! 폰과 주고받는 바이트. 케이블이면 그대로, 네트워크면 TLS로 보냄.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::Resumption;
use rustls::crypto::{ring, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, IpAddr, Ipv4Addr, PrivateKeyDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme};

use crate::identity::{Id, Identity};

/// 읽는 쪽과 쓰는 쪽이 따로 가짐.
#[derive(Clone)]
pub(crate) struct Stream {
    socket: Arc<TcpStream>,
    tls: Option<Arc<Mutex<ClientConnection>>>,
    /// 받았지만 아직 풀지 않은 것. 읽는 쪽만 씀.
    encrypted: Vec<u8>,
}

impl Stream {
    pub fn plain(socket: TcpStream) -> Stream {
        Stream { socket: Arc::new(socket), tls: None, encrypted: Vec::new() }
    }

    /// TLS로 서로 확인함. `expected`가 없으면 누구든 받아들이므로, 돌려준 지문을 직접 확인해야 함.
    pub fn secure(socket: TcpStream, identity: &Identity, expected: Option<Id>) -> io::Result<(Stream, Id)> {
        // 양자내성 키 교환이 없다는 이유로 권장하지 않음. 폰(Android 10~16)도 지원하지 않아 바꿔도 달라지지 않음.
        #[allow(deprecated)]
        let provider = Arc::new(ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned { expected, provider }))
            .with_client_auth_cert(
                vec![CertificateDer::from(identity.certificate.clone())],
                PrivateKeyDer::try_from(identity.key.clone()).map_err(io::Error::other)?,
            )
            .map_err(io::Error::other)?;
        config.resumption = Resumption::disabled();
        // 이름은 확인하지 않음. 믿을지는 지문으로 정함.
        let name = ServerName::IpAddress(IpAddr::V4(Ipv4Addr::from([0, 0, 0, 0])));
        let mut tls = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
        while tls.is_handshaking() {
            tls.complete_io(&mut &socket)?;
        }
        let certificate = tls.peer_certificates().and_then(|c| c.first()).ok_or(io::ErrorKind::InvalidData)?;
        let id = Id::of(certificate);
        Ok((Stream { socket: Arc::new(socket), tls: Some(Arc::new(Mutex::new(tls))), encrypted: Vec::new() }, id))
    }

    pub fn socket(&self) -> &TcpStream {
        &self.socket
    }

    pub fn close(&self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(tls) = &self.tls else { return (&*self.socket).read(buf) };
        let mut ended = false;
        loop {
            {
                let mut tls = tls.lock().unwrap();
                // 푼 것을 먼저 넘김. 풀어서 쌓아 둘 수 있는 양에는 한도가 있어, 넘기지 않고 계속 풀면 실패함.
                match tls.reader().read(buf) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    // 인사 없이 끊긴 것. 프레임 중간에서 잘렸는지는 프레임을 읽는 쪽에서 확인함.
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(0),
                    other => return other,
                }
                if ended || !self.encrypted.is_empty() {
                    let mut rest = &self.encrypted[..];
                    // 받은 것이 없으면 연결이 끝났음을 알림.
                    tls.read_tls(&mut rest)?;
                    let used = self.encrypted.len() - rest.len();
                    self.encrypted.drain(..used);
                    tls.process_new_packets().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    while tls.wants_write() {
                        tls.write_tls(&mut &*self.socket)?;
                    }
                    continue;
                }
            }
            // 기다리는 동안 쓰는 쪽을 막지 않게 잠그지 않음.
            let mut new = [0; 16 * 1024];
            let n = (&*self.socket).read(&mut new)?;
            self.encrypted.extend_from_slice(&new[..n]);
            ended = n == 0;
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(tls) = &self.tls else { return (&*self.socket).write(buf) };
        let mut tls = tls.lock().unwrap();
        let n = tls.writer().write(buf)?;
        while tls.wants_write() {
            tls.write_tls(&mut &*self.socket)?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// TLS 오류면 그 내용.
pub(crate) fn tls_error(e: &io::Error) -> Option<&Error> {
    e.get_ref()?.downcast_ref()
}

/// 등록한 폰의 인증서만 믿음.
#[derive(Debug)]
struct Pinned {
    expected: Option<Id>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        match self.expected {
            Some(id) if id != Id::of(certificate) => {
                Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure))
            }
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.2는 쓰지 않음".into()))
    }

    /// 상대가 그 인증서의 키를 가졌는지 확인.
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signature, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{ServerConfig, ServerConnection};
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;

    /// 큰 프레임 뒤에 작은 프레임이 붙어 한꺼번에 도착하는 경우.
    #[test]
    fn reads_large_and_small_records_that_arrive_together() {
        const LARGE: usize = 16 * 1024;
        const SMALL: usize = 100;
        let phone = Identity::create();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            #[allow(deprecated)]
            let config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from(phone.certificate.clone())],
                    PrivateKeyDer::try_from(phone.key.clone()).unwrap(),
                )
                .unwrap();
            let mut tls = ServerConnection::new(Arc::new(config)).unwrap();
            let (mut socket, _) = listener.accept().unwrap();
            while tls.is_handshaking() || tls.wants_write() {
                tls.complete_io(&mut socket).unwrap();
            }
            let mut all = Vec::new();
            for size in [LARGE, SMALL].repeat(20) {
                tls.writer().write_all(&vec![7; size]).unwrap();
                while tls.wants_write() {
                    tls.write_tls(&mut all).unwrap();
                }
            }
            socket.write_all(&all).unwrap();
            thread::sleep(Duration::from_secs(5));
        });
        let (mut stream, _) = Stream::secure(TcpStream::connect(addr).unwrap(), &Identity::create(), None).unwrap();
        // 모두 도착한 뒤에 읽음.
        thread::sleep(Duration::from_millis(300));
        let mut got = vec![0; (LARGE + SMALL) * 20];
        stream.read_exact(&mut got).unwrap();
        assert!(got.iter().all(|b| *b == 7));
    }
}
