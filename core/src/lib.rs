//! Clampcam PC 코어. 화면이나 가상 카메라에 의존하지 않음.

pub mod adb;
pub mod find;
pub mod frame;
pub mod identity;
pub mod link;
pub mod message;
pub mod pair;
mod plugged;
pub mod receive;
pub mod session;
pub mod stats;
mod stream;
pub mod tether;
pub mod trouble;

/// 폰이 대기하는 추상 유닉스 소켓 이름.
pub const PHONE_SOCKET: &str = "clampcam";
/// `adb`로 폰 앱을 열 때 쓰는 구성 요소 이름.
pub const PHONE_ACTIVITY: &str = "app.clampcam/.MainActivity";
/// 폰이 네트워크에서 기본으로 쓰는 포트.
pub const WIFI_PORT: u16 = 28470;
pub const PROTOCOL_VERSION: u32 = 1;
