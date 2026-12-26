//! USB 디버깅 경로. `adb` 실행 파일을 호출해 폰을 찾고 포트를 연결.

use std::env;
use std::fmt;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::identity::Store;
use crate::plugged;
use crate::{PHONE_ACTIVITY, PHONE_SOCKET};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceState {
    Ready,
    Unauthorized,
    Offline,
    /// Linux에서 udev 규칙이 없을 때.
    NoPermission,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub state: DeviceState,
    pub model: Option<String>,
}

impl Device {
    pub fn label(&self) -> &str {
        self.model.as_deref().unwrap_or(&self.serial)
    }
}

/// 연결할 수 없는 이유. 화면에는 원인 하나와 행동 하나만 표시.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    AdbMissing,
    AdbFailed(String),
    NoDevice,
    Unauthorized { device: String },
    Offline { device: String },
    NoPermission,
    NotFound { serial: String },
    /// USB로 꽂혀 있지만 디버깅이 꺼진 것으로 보임.
    DebuggingOff { device: String },
    /// 폰에 Clampcam이 없음.
    AppMissing { device: String },
    Several(Vec<Device>),
}

impl Problem {
    pub fn action(&self) -> &'static str {
        match self {
            Problem::AdbMissing => "Android platform-tools를 설치하거나 CLAMPCAM_ADB에 adb 경로를 지정하세요.",
            Problem::AdbFailed(_) => "케이블을 뽑았다가 다시 꽂으세요.",
            Problem::NoDevice => "데이터 전송이 되는 케이블인지, 폰의 USB 디버깅이 켜져 있는지 확인하세요.",
            Problem::Unauthorized { .. } => "폰 화면에서 USB 디버깅을 허용하세요.",
            Problem::Offline { .. } => "폰 잠금을 풀고 케이블을 다시 꽂으세요.",
            Problem::NoPermission => "Android용 udev 규칙을 설치한 뒤 케이블을 다시 꽂으세요.",
            Problem::NotFound { .. } => "clampcam-cli devices로 연결된 폰을 확인하세요.",
            Problem::DebuggingOff { .. } => "폰의 개발자 옵션에서 USB 디버깅을 켜세요.",
            Problem::AppMissing { .. } => "폰에 Clampcam을 설치하세요.",
            Problem::Several(_) => "--serial로 사용할 폰을 지정하세요.",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::AdbMissing => write!(f, "adb를 찾을 수 없습니다."),
            Problem::AdbFailed(e) => write!(f, "adb 오류: {e}"),
            Problem::NoDevice => write!(f, "폰이 감지되지 않습니다."),
            Problem::Unauthorized { device } => write!(f, "{device}이(가) 이 PC를 아직 허용하지 않았습니다."),
            Problem::Offline { device } => write!(f, "{device}이(가) 응답하지 않습니다."),
            Problem::NoPermission => write!(f, "USB 장치에 접근할 권한이 없습니다."),
            Problem::NotFound { serial } => write!(f, "{serial} 폰을 찾을 수 없습니다."),
            Problem::DebuggingOff { device } => write!(f, "{device}의 USB 디버깅이 꺼져 있습니다."),
            Problem::AppMissing { device } => write!(f, "{device}에 Clampcam이 없습니다."),
            Problem::Several(devices) => {
                let names: Vec<_> = devices.iter().map(|d| format!("{} ({})", d.label(), d.serial)).collect();
                write!(f, "폰이 여러 대 연결되어 있습니다: {}", names.join(", "))
            }
        }
    }
}

impl std::error::Error for Problem {}

#[derive(Clone)]
pub struct Adb {
    path: PathBuf,
}

impl Adb {
    pub fn at(path: impl Into<PathBuf>) -> Adb {
        Adb { path: path.into() }
    }

    /// 순서: `CLAMPCAM_ADB`, 실행 파일 옆, SDK, `PATH`, Clampcam이 내려받은 것.
    pub fn find() -> Result<Adb, Problem> {
        if let Some(path) = env::var_os("CLAMPCAM_ADB") {
            return Ok(Adb::at(path));
        }
        let name = format!("adb{}", env::consts::EXE_SUFFIX);
        let beside = env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        let sdk = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .iter()
            .filter_map(env::var_os)
            .map(|p| PathBuf::from(p).join("platform-tools"));
        let path = env::var_os("PATH").unwrap_or_default();
        let downloaded = Store::open().ok().map(|s| s.tools());
        beside
            .into_iter()
            .chain(sdk)
            .chain(env::split_paths(&path))
            .chain(downloaded)
            .map(|dir| dir.join(&name))
            .find(|p| p.is_file())
            .map(Adb::at)
            .ok_or(Problem::AdbMissing)
    }

    fn run(&self, args: &[&str]) -> Result<String, Problem> {
        let mut command = Command::new(&self.path);
        command.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let out = command.output().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Problem::AdbMissing,
            _ => Problem::AdbFailed(e.to_string()),
        })?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(Problem::AdbFailed(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
        }
    }

    pub fn devices(&self) -> Result<Vec<Device>, Problem> {
        Ok(parse_devices(&self.run(&["devices", "-l"])?))
    }

    /// 지금 연결할 폰을 고르거나, 고를 수 없는 이유를 돌려줌.
    pub fn choose(&self, serial: Option<&str>) -> Result<Device, Problem> {
        choose(self.devices()?, serial).map_err(|p| match p {
            Problem::NoDevice => match plugged::phone() {
                Some(device) => Problem::DebuggingOff { device },
                None => p,
            },
            other => other,
        })
    }

    /// 허용하지 않은 폰에 허용 창을 다시 띄움.
    pub fn ask_again(&self) -> Result<(), Problem> {
        self.run(&["reconnect", "offline"]).map(drop)
    }

    /// 폰의 소켓을 PC의 빈 포트에 연결.
    pub fn forward(&self, serial: &str) -> Result<Forward, Problem> {
        let target = format!("localabstract:{PHONE_SOCKET}");
        let out = self.run(&["-s", serial, "forward", "tcp:0", &target])?;
        let port = out
            .trim()
            .parse()
            .map_err(|_| Problem::AdbFailed(format!("포트 번호를 읽을 수 없음: {}", out.trim())))?;
        Ok(Forward { adb: self.clone(), serial: serial.to_owned(), port })
    }

    /// 폰에서 Clampcam을 엶.
    pub fn open_app(&self, device: &Device) -> Result<(), Problem> {
        let out = self.run(&["-s", &device.serial, "shell", "am", "start", "-n", PHONE_ACTIVITY])?;
        if out.contains("does not exist") {
            return Err(Problem::AppMissing { device: device.label().to_owned() });
        }
        // `am`은 실패해도 종료 코드가 0일 수 있음.
        match out.lines().find(|l| l.trim_start().starts_with("Error")) {
            Some(line) => Err(Problem::AdbFailed(line.trim().to_owned())),
            None => Ok(()),
        }
    }
}

/// 사라질 때 포트 연결을 정리.
pub struct Forward {
    adb: Adb,
    serial: String,
    port: u16,
}

impl Forward {
    pub fn addr(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.port).into()
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        let _ = self.adb.run(&["-s", &self.serial, "forward", "--remove", &format!("tcp:{}", self.port)]);
    }
}

fn parse_devices(output: &str) -> Vec<Device> {
    output
        .lines()
        .skip_while(|l| !l.starts_with("List of devices"))
        .skip(1)
        .filter_map(|line| {
            let (serial, rest) = line.trim().split_once(char::is_whitespace)?;
            let rest = rest.trim_start();
            let state = match rest.split_whitespace().next()? {
                "device" => DeviceState::Ready,
                "unauthorized" => DeviceState::Unauthorized,
                "offline" => DeviceState::Offline,
                _ if rest.starts_with("no permissions") => DeviceState::NoPermission,
                other => DeviceState::Other(other.to_owned()),
            };
            let model = rest
                .split_whitespace()
                .find_map(|w| w.strip_prefix("model:"))
                .map(|m| m.replace('_', " "));
            Some(Device { serial: serial.to_owned(), state, model })
        })
        .collect()
}

fn choose(devices: Vec<Device>, serial: Option<&str>) -> Result<Device, Problem> {
    let mut candidates = devices;
    if let Some(serial) = serial {
        candidates.retain(|d| d.serial == serial);
        if candidates.is_empty() {
            return Err(Problem::NotFound { serial: serial.to_owned() });
        }
    }
    let ready: Vec<&Device> = candidates.iter().filter(|d| d.state == DeviceState::Ready).collect();
    match ready.as_slice() {
        [one] => return Ok((*one).clone()),
        [] => {}
        many => {
            return Err(Problem::Several(many.iter().map(|d| (*d).clone()).collect()));
        }
    }
    let first = candidates.first().ok_or(Problem::NoDevice)?;
    let device = first.label().to_owned();
    Err(match &first.state {
        DeviceState::Unauthorized => Problem::Unauthorized { device },
        DeviceState::NoPermission => Problem::NoPermission,
        DeviceState::Other(s) => Problem::AdbFailed(format!("{device}: {s}")),
        DeviceState::Offline | DeviceState::Ready => Problem::Offline { device },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "* daemon not running; starting now at tcp:5037\n\
        * daemon started successfully\n\
        List of devices attached\n\
        R5CX10ABCDE            device usb:1-2 product:e1q model:SM_S921N device:e1q transport_id:3\n\
        0A1B2C                 unauthorized usb:1-3 transport_id:4\n\
        usbdev                 no permissions (missing udev rules? user is in the plugdev group); see [http://developer.android.com/tools/device.html] usb:1-4 transport_id:5\n\n";

    #[test]
    fn reads_device_list() {
        let d = parse_devices(LIST);
        assert_eq!(d.len(), 3);
        assert_eq!((d[0].label(), &d[0].state), ("SM S921N", &DeviceState::Ready));
        assert_eq!((d[1].label(), &d[1].state), ("0A1B2C", &DeviceState::Unauthorized));
        assert_eq!(d[2].state, DeviceState::NoPermission);
    }

    #[test]
    fn picks_the_only_ready_phone_even_with_others_pending() {
        assert_eq!(choose(parse_devices(LIST), None).unwrap().serial, "R5CX10ABCDE");
    }

    #[test]
    fn explains_why_no_phone_can_be_used() {
        let list = |body: &str| parse_devices(&format!("List of devices attached\n{body}"));
        assert_eq!(choose(list(""), None), Err(Problem::NoDevice));
        assert_eq!(choose(list("A unauthorized"), None), Err(Problem::Unauthorized { device: "A".into() }));
        assert_eq!(choose(list("A offline"), None), Err(Problem::Offline { device: "A".into() }));
        assert_eq!(choose(list("A device"), Some("B")), Err(Problem::NotFound { serial: "B".into() }));
        assert!(matches!(choose(list("A device\nB device"), None), Err(Problem::Several(n)) if n.len() == 2));
        assert_eq!(choose(list("A device\nB device"), Some("B")).unwrap().serial, "B");
    }
}
