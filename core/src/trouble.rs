//! 연결하거나 송출하지 못하는 까닭. 원인 하나와 해결 방법 하나로 나눔.

use std::fmt;
use std::io;

use crate::adb::Problem;
use crate::frame::FrameError;
use crate::session::ConnectError;

#[derive(Debug)]
pub enum Trouble {
    /// 케이블 쪽 문제.
    Adb(Problem),
    /// 케이블로 연결된 폰도, 등록한 폰도 없음.
    NoPhone(Problem),
    /// Wi-Fi만 쓰려는데 등록한 폰이 없음.
    NoneRegistered,
    /// 등록한 폰이 네트워크에 보이지 않음.
    NotFound { phones: Vec<String> },
    /// 등록한 폰은 찾았지만 연결하지 못함.
    Phone { name: String, error: ConnectError },
    /// 케이블로 연결된 폰과 연결하지 못함.
    Connect(ConnectError),
    Both(Box<Trouble>, Box<Trouble>),
    /// 폰에 없는 렌즈를 고름.
    NoLens { ids: Vec<String> },
    /// 폰이 카메라를 멈춤. 값은 `state`의 `reason`.
    Camera(String),
    /// 송출 중에 끊김.
    Lost(String),
    Io(io::Error),
}

impl Trouble {
    /// 다시 연결해도 나아지지 않음.
    pub fn is_final(&self) -> bool {
        matches!(self, Trouble::NoLens { .. } | Trouble::NoneRegistered)
    }

    pub fn action(&self) -> Option<&'static str> {
        const CHECK_PHONE: &str = "폰에서 Clampcam을 열고, 폰과 PC가 같은 네트워크에 있는지 확인하세요.";
        Some(match self {
            Trouble::Adb(p) => p.action(),
            Trouble::NoneRegistered => "먼저 clampcam-cli pair를 실행하세요.",
            Trouble::NotFound { .. } => CHECK_PHONE,
            Trouble::Phone { error, .. } => match error {
                ConnectError::NotRegistered => "clampcam-cli pair를 실행해 다시 등록하세요.",
                ConnectError::Busy => "그 PC에서 Clampcam을 끝내세요.",
                ConnectError::AppNotOpen | ConnectError::NoAnswer | ConnectError::Io(_) => CHECK_PHONE,
                _ => return None,
            },
            Trouble::Camera(reason) => match reason.as_str() {
                "camera_in_use" => "그 앱을 닫으세요.",
                "permission" => "폰에서 카메라 권한을 허용하세요.",
                "camera_error" => "폰 앱을 다시 여세요.",
                _ => return None,
            },
            _ => return None,
        })
    }

    /// 문제와 해결 방법.
    pub fn explain(&self) -> String {
        match (self, self.action()) {
            (Trouble::NoPhone(p), _) => {
                format!("{p}\n{}\n케이블 없이 쓰려면 clampcam-cli pair를 실행하세요.", p.action())
            }
            (Trouble::Both(usb, wifi), _) => format!("USB: {}\nWi-Fi: {}", usb.explain(), wifi.explain()),
            (_, Some(action)) => format!("{self}\n{action}"),
            (_, None) => self.to_string(),
        }
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trouble::Adb(p) | Trouble::NoPhone(p) => p.fmt(f),
            Trouble::NoneRegistered => write!(f, "등록한 폰이 없습니다."),
            Trouble::NotFound { phones } => write!(f, "Wi-Fi에서 {}을(를) 찾지 못했습니다.", phones.join(", ")),
            Trouble::Phone { name, error } => write!(f, "{name}: {error}"),
            Trouble::Connect(e) => e.fmt(f),
            Trouble::Both(usb, wifi) => write!(f, "USB: {usb} Wi-Fi: {wifi}"),
            Trouble::NoLens { ids } => write!(f, "사용할 수 있는 렌즈: {}", ids.join(", ")),
            Trouble::Camera(reason) => match reason.as_str() {
                "camera_in_use" => write!(f, "다른 앱이 폰 카메라를 사용 중입니다."),
                "permission" => write!(f, "폰에서 카메라를 쓸 권한이 없습니다."),
                "camera_error" => write!(f, "폰 카메라를 열 수 없습니다."),
                other => write!(f, "송출이 중지되었습니다: {other}"),
            },
            Trouble::Lost(why) => write!(f, "연결이 끊겼습니다: {why}"),
            Trouble::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Trouble {}

impl From<Problem> for Trouble {
    fn from(p: Problem) -> Trouble {
        Trouble::Adb(p)
    }
}

impl From<ConnectError> for Trouble {
    fn from(e: ConnectError) -> Trouble {
        Trouble::Connect(e)
    }
}

impl From<FrameError> for Trouble {
    fn from(e: FrameError) -> Trouble {
        Trouble::Lost(e.to_string())
    }
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Trouble {
        Trouble::Io(e)
    }
}
