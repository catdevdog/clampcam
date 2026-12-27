//! 화면에 보내는 상태. 문구는 화면 쪽에서 언어에 맞춰 정하므로 코드와 값만 담음.

use clampcam_core::adb::{Device, Problem};
use clampcam_core::identity::Id;
use clampcam_core::link::Route;
use clampcam_core::message::{Battery, Lens, State};
use clampcam_core::session::ConnectError;
use clampcam_core::trouble::Trouble;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub version: &'static str,
    pub camera: Camera,
    pub phase: Phase,
    pub link: Option<Linked>,
    /// 케이블과 Wi-Fi로 각각 연결하지 못하는 까닭.
    pub usb: Option<Issue>,
    pub wifi: Option<Issue>,
    /// 연결은 됐지만 영상을 받지 못하는 까닭.
    pub stream: Option<Issue>,
    /// 다른 앱에 영상을 내보내는지.
    pub on: bool,
    /// 내보내기 시작한 시각. 1970년부터의 밀리초.
    pub since: Option<u64>,
    pub phones: Vec<Registered>,
    pub settings: Settings,
    pub qr: Option<Qr>,
    pub download: Download,
}

/// Windows의 가상 카메라.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Camera {
    Checking,
    /// 아직 등록하지 않음.
    Missing,
    /// 등록한 뒤에 Clampcam이 바뀜.
    Outdated,
    Installing,
    Ready,
    /// Windows 설정에서 카메라를 꺼 둠.
    Denied,
    /// 다른 Clampcam이 켜 둠.
    Taken,
    /// 실행 파일 옆에 DLL이 없음. 압축을 풀지 않고 실행한 경우.
    Incomplete,
    /// 이 Windows에는 기능이 없음.
    Unsupported,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Searching,
    Linked,
    /// 끊겨서 다시 연결하는 중.
    Lost,
    /// 사용자가 폰에서 중지함.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Linked {
    pub phone: String,
    pub route: Route,
    /// 테더링 때문에 PC의 인터넷이 폰을 거쳐 나감.
    pub internet: bool,
    pub lenses: Vec<Lens>,
    /// 폰이 카메라를 열기 전에는 없음.
    pub state: Option<State>,
    /// 폰이 알려 주기 전에는 없음. 예전 폰 앱은 알려 주지 않음.
    pub battery: Option<Battery>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Registered {
    pub id: Id,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Qr {
    /// 한 변의 칸 수.
    pub size: usize,
    /// 어두운 칸을 그리는 SVG 경로.
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Download {
    Idle,
    Running,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub mbps: u32,
    /// 연결되면 바로 내보냄.
    pub auto: bool,
    pub mirror: bool,
    pub upside_down: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { width: 1920, height: 1080, fps: 30, mbps: 8, auto: true, mirror: false, upside_down: false }
    }
}

impl Settings {
    /// 저장 파일이나 화면이 잘못된 값을 주면 바로잡음.
    pub fn checked(self) -> Settings {
        let known = matches!((self.width, self.height), (1920, 1080) | (1280, 720));
        let (width, height) = if known { (self.width, self.height) } else { (1920, 1080) };
        Settings {
            width,
            height,
            fps: if self.fps == 60 { 60 } else { 30 },
            mbps: self.mbps.clamp(2, 20),
            ..self
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub phone: Option<String>,
    /// 기계가 남긴 설명. 원인을 모를 때 그대로 보여 줌.
    pub detail: Option<String>,
    pub devices: Vec<Choice>,
}

/// USB 폰이 여러 대일 때 고를 것.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub serial: String,
    pub name: String,
}

/// (케이블, Wi-Fi, 영상) 문제.
pub type Issues = (Option<Issue>, Option<Issue>, Option<Issue>);

pub fn issues(trouble: &Trouble) -> Issues {
    match trouble {
        Trouble::Adb(p) => (Some(usb(p)), None, None),
        Trouble::NoPhone(p) => (Some(usb(p)), Some(issue("none_registered")), None),
        Trouble::NoneRegistered => (None, Some(issue("none_registered")), None),
        Trouble::NotFound { phones } => {
            (None, Some(Issue { phone: Some(phones.join(", ")), ..issue("not_found") }), None)
        }
        Trouble::Phone { name, error } => (None, Some(connect(error, Some(name))), None),
        Trouble::Connect(e) => (Some(connect(e, None)), None, None),
        Trouble::Both(a, b) => (issues(a).0, issues(b).1, None),
        Trouble::NoLens { .. } => (None, None, Some(issue("no_lens"))),
        Trouble::Camera(reason) => (
            None,
            None,
            Some(match reason.as_str() {
                "camera_in_use" => issue("camera_in_use"),
                "permission" => issue("permission"),
                "camera_error" => issue("camera_error"),
                other => detailed("unknown", other),
            }),
        ),
        Trouble::Lost(why) => (None, None, Some(detailed("lost", why))),
        Trouble::Io(e) => (None, None, Some(detailed("unknown", &e.to_string()))),
    }
}

fn issue(code: &'static str) -> Issue {
    Issue { code, ..Issue::default() }
}

fn detailed(code: &'static str, detail: &str) -> Issue {
    Issue { detail: Some(detail.to_owned()), ..issue(code) }
}

fn usb(problem: &Problem) -> Issue {
    let about = |code, device: &String| Issue { phone: Some(device.clone()), ..issue(code) };
    match problem {
        Problem::AdbMissing => issue("adb_missing"),
        Problem::AdbFailed(e) => detailed("adb_failed", e),
        Problem::NoDevice | Problem::NotFound { .. } => issue("no_device"),
        Problem::NoPermission => issue("no_permission"),
        Problem::Unauthorized { device } => about("unauthorized", device),
        Problem::Offline { device } => about("offline", device),
        Problem::DebuggingOff { device } => about("debugging_off", device),
        Problem::AppMissing { device } => about("app_missing", device),
        Problem::Several(devices) => {
            let choice = |d: &Device| Choice { serial: d.serial.clone(), name: d.label().to_owned() };
            Issue { devices: devices.iter().map(choice).collect(), ..issue("several") }
        }
    }
}

fn connect(error: &ConnectError, phone: Option<&String>) -> Issue {
    let found = match error {
        ConnectError::AppNotOpen => issue("app_closed"),
        ConnectError::NotRegistered => issue("not_registered"),
        ConnectError::Busy => issue("busy"),
        ConnectError::NoAnswer => issue("no_answer"),
        ConnectError::VersionMismatch { .. } => issue("version"),
        ConnectError::WrongPhone | ConnectError::Rejected(_) | ConnectError::BadData(_) | ConnectError::Io(_) => {
            detailed("unknown", &error.to_string())
        }
    };
    Issue { phone: phone.cloned(), ..found }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_cable_and_wifi_problems_apart() {
        let cable = Trouble::Adb(Problem::Unauthorized { device: "폰".into() });
        let wifi = Trouble::NotFound { phones: vec!["폰".into()] };
        let (usb, wifi, stream) = issues(&Trouble::Both(cable.into(), wifi.into()));
        assert_eq!((usb.unwrap().code, wifi.unwrap().code, stream), ("unauthorized", "not_found", None));
    }

    #[test]
    fn repairs_broken_settings() {
        let odd = Settings { width: 7, height: 9, fps: 45, mbps: 500, ..Settings::default() }.checked();
        assert_eq!((odd.width, odd.height, odd.fps, odd.mbps), (1920, 1080, 30, 20));
    }
}
