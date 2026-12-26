//! 서비스 안에서 도는 코드라 화면에 쓸 수 없음.
//!
//! 관리자가 `HKLM\SOFTWARE\Clampcam`의 `Log`에 파일 경로를 넣으면 그 파일에 남김.
//! 카메라 서비스(LocalService)가 쓸 수 있는 파일이어야 함.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::OnceLock;

use windows::core::w;

use crate::install::{read_value, SETTINGS_KEY};

pub fn write(line: std::fmt::Arguments) {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    let Some(path) = PATH.get_or_init(|| read_value(SETTINGS_KEY, w!("Log"))) else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let at = unsafe { windows::Win32::Media::MediaFoundation::MFGetSystemTime() } / 10_000;
        let _ = f.write_all(format!("{at} [{}] {line}\n", std::process::id()).as_bytes());
    }
}

macro_rules! log {
    ($($t:tt)*) => { $crate::log::write(format_args!($($t)*)) };
}
pub(crate) use log;
