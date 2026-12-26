//! Windows 11 가상 카메라.
//!
//! 같은 코드가 두 곳에서 쓰임.
//! - DLL: Windows의 Frame Server 서비스가 불러와 Zoom 같은 앱에 영상을 줌
//! - 라이브러리: PC 도구가 카메라를 켜고, H.264를 풀어 DLL에 넘김
//!
//! 둘은 공유 메모리로 이어짐. 배치는 [`layout`] 참고.

pub mod layout;
pub mod notice;
pub mod pace;
pub mod scale;
pub mod turn;

#[cfg(windows)]
mod activate;
#[cfg(windows)]
pub mod camera;
#[cfg(windows)]
pub mod decoder;
#[cfg(windows)]
pub mod display;
#[cfg(windows)]
mod dll;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
mod log;
#[cfg(windows)]
pub mod shared;
#[cfg(windows)]
mod source;
#[cfg(windows)]
mod stream;

/// 앱의 카메라 목록에 나오는 이름.
pub const NAME: &str = "Clampcam";
