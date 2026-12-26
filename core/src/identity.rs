//! 이 PC의 키와 인증서, 등록한 폰의 목록.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use rcgen::{CertificateParams, DnType, KeyPair};
use ring::digest::{digest, SHA256};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// 인증서의 SHA-256. 기기를 알아보는 번호로 씀.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(pub [u8; 32]);

impl Id {
    pub fn of(certificate: &[u8]) -> Id {
        Id(digest(&SHA256, certificate).as_ref().try_into().expect("SHA-256은 32바이트"))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&to_hex(&self.0))
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Id, D::Error> {
        let bytes = from_hex(&String::deserialize(d)?);
        bytes.and_then(|b| b.try_into().ok()).map(Id).ok_or_else(|| serde::de::Error::custom("잘못된 지문"))
    }
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// 이 PC의 키와 자체 서명 인증서.
pub struct Identity {
    pub id: Id,
    pub(crate) certificate: Vec<u8>,
    pub(crate) key: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct SavedIdentity {
    key: String,
    certificate: String,
}

impl Identity {
    pub fn create() -> Identity {
        let key = KeyPair::generate().expect("키 만들기는 실패하지 않음");
        let mut params = CertificateParams::default();
        params.distinguished_name.push(DnType::CommonName, "Clampcam");
        // 만료로 연결이 끊기지 않게 길게 잡음. 믿을지는 인증서의 지문으로 정함.
        params.not_before = rcgen::date_time_ymd(2020, 1, 1);
        params.not_after = rcgen::date_time_ymd(2049, 12, 31);
        let certificate = params.self_signed(&key).expect("인증서 만들기는 실패하지 않음").der().to_vec();
        Identity { id: Id::of(&certificate), certificate, key: key.serialize_der() }
    }
}

/// 등록한 폰.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Phone {
    pub id: Id,
    pub name: String,
    /// 마지막으로 연결된 주소.
    pub addr: Option<SocketAddr>,
}

const PHONES: &str = "phones.json";

/// 사용자 폴더에 저장하는 정보.
#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open() -> io::Result<Store> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let dir = var("CLAMPCAM_HOME")
            .or_else(|| if cfg!(windows) { Some(var("APPDATA")?.join("Clampcam")) } else { None })
            .or_else(|| Some(var("XDG_CONFIG_HOME")?.join("clampcam")))
            .or_else(|| Some(var("HOME")?.join(".config/clampcam")))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "사용자 폴더를 찾을 수 없습니다."))?;
        Ok(Store::at(dir))
    }

    pub fn at(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    /// 내려받은 Android 도구를 두는 곳.
    pub fn tools(&self) -> PathBuf {
        self.dir.join("platform-tools")
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// 저장한 것이 없으면 기본값.
    pub fn read<T: DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        match fs::read(self.dir.join(name)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, name: &str, value: &impl Serialize) -> io::Result<()> {
        self.write(&self.dir.join(name), &serde_json::to_vec_pretty(value)?)
    }

    /// 처음이면 만들어 저장함.
    pub fn identity(&self) -> io::Result<Identity> {
        let path = self.dir.join("identity.json");
        match fs::read(&path) {
            Ok(bytes) => {
                let saved: SavedIdentity = serde_json::from_slice(&bytes)?;
                let (Some(key), Some(certificate)) = (from_hex(&saved.key), from_hex(&saved.certificate)) else {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{} 파일이 손상되었습니다.", path.display())));
                };
                Ok(Identity { id: Id::of(&certificate), certificate, key })
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let new = Identity::create();
                let saved = SavedIdentity { key: to_hex(&new.key), certificate: to_hex(&new.certificate) };
                self.write(&path, &serde_json::to_vec(&saved)?)?;
                Ok(new)
            }
            Err(e) => Err(e),
        }
    }

    /// 최근에 쓴 폰부터.
    pub fn phones(&self) -> io::Result<Vec<Phone>> {
        self.read(PHONES)
    }

    /// 새로 등록하거나 정보를 고치고 맨 앞에 둠.
    pub fn remember(&self, phone: Phone) -> io::Result<()> {
        let before = self.phones()?;
        let mut phones = before.clone();
        phones.retain(|p| p.id != phone.id);
        phones.insert(0, phone);
        if phones == before {
            return Ok(());
        }
        self.save(PHONES, &phones)
    }

    pub fn forget(&self, id: Id) -> io::Result<()> {
        let mut phones = self.phones()?;
        phones.retain(|p| p.id != id);
        self.save(PHONES, &phones)
    }

    /// 쓰다가 꺼져도 이전 내용이 남게 함. 키가 들어 있으므로 다른 사용자는 읽을 수 없게 함.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    }
}
