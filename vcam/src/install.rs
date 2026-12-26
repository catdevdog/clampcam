//! DLL을 Windows에 등록함. 관리자 권한이 필요하며 한 번만 하면 됨.
//!
//! 카메라 서비스는 사용자 폴더를 읽지 못하므로 `Program Files`에 복사함.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HANDLE, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::camera::clsid_text;

pub const DLL: &str = "clampcam_vcam.dll";
pub const SETTINGS_KEY: &str = "SOFTWARE\\Clampcam";

/// 실행 파일과 함께 배포되는 DLL.
pub fn bundled() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|exe| exe.with_file_name(DLL)).filter(|dll| dll.exists())
}

fn class_key() -> String {
    format!("SOFTWARE\\Classes\\CLSID\\{}", clsid_text())
}

fn target() -> PathBuf {
    let base = std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into());
    PathBuf::from(base).join("Clampcam").join(DLL)
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    /// 등록된 것이 `dll`과 다름.
    Different,
    Ready,
}

pub fn state(dll: &Path) -> State {
    let Some(path) = read(&format!("{}\\InprocServer32", class_key())) else { return State::Missing };
    match (std::fs::read(path), std::fs::read(dll)) {
        (Err(_), _) => State::Missing,
        (Ok(a), Ok(b)) if a != b => State::Different,
        _ => State::Ready,
    }
}

pub fn install(dll: &Path) -> io::Result<()> {
    // 복사 기능을 쓰면 '인터넷에서 받은 파일' 표시까지 따라가 서비스가 불러오지 못할 수 있음.
    let data = std::fs::read(dll)?;
    let target = target();
    std::fs::create_dir_all(target.parent().unwrap())?;
    set_aside(&target)?;
    std::fs::write(&target, data)?;
    let class = class_key();
    write(&class, PCWSTR::null(), crate::NAME)?;
    let server = format!("{class}\\InprocServer32");
    write(&server, PCWSTR::null(), &target.to_string_lossy())?;
    write(&server, w!("ThreadingModel"), "Both")
}

pub fn uninstall() -> io::Result<()> {
    for key in [class_key(), SETTINGS_KEY.into()] {
        match unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(key)) } {
            ERROR_FILE_NOT_FOUND => {}
            other => check(other)?,
        }
    }
    let target = target();
    set_aside(&target)?;
    // 남은 파일이 있으면 지워지지 않음. 그 파일은 다시 시작할 때 지워짐.
    let _ = std::fs::remove_dir(target.parent().unwrap());
    Ok(())
}

/// 있던 DLL을 치움. 서비스가 쓰는 중이면 지울 수 없지만 이름은 바꿀 수 있음.
fn set_aside(target: &Path) -> io::Result<()> {
    for old in std::fs::read_dir(target.parent().unwrap()).into_iter().flatten().flatten() {
        if old.path().extension().is_some_and(|e| e == "old") {
            let _ = std::fs::remove_file(old.path());
        }
    }
    match std::fs::remove_file(target) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {}
    }
    let old = (0..).map(|i| target.with_extension(format!("{i}.old"))).find(|p| !p.exists()).unwrap();
    std::fs::rename(target, &old)?;
    unsafe { MoveFileExW(&HSTRING::from(old.as_path()), None, MOVEFILE_DELAY_UNTIL_REBOOT) }.map_err(Into::into)
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// 이 프로그램을 관리자 권한으로 다시 실행하고 끝나길 기다림. Windows가 허용할지 묻는 창을 띄움.
pub fn run_as_admin(args: &str) -> io::Result<bool> {
    let program = HSTRING::from(std::env::current_exe()?.as_path());
    let args = HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)?;
        let process = OwnedHandle::from_raw_handle(info.hProcess.0);
        WaitForSingleObject(HANDLE(process.as_raw_handle()), INFINITE);
        let mut code = 1;
        GetExitCodeProcess(HANDLE(process.as_raw_handle()), &mut code)?;
        Ok(code == 0)
    }
}

fn write(key: &str, name: PCWSTR, value: &str) -> io::Result<()> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes = size_of_val(value.as_slice()) as u32;
    check(unsafe {
        RegSetKeyValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), name, REG_SZ.0, Some(value.as_ptr().cast()), bytes)
    })
}

/// 키의 기본값.
fn read(key: &str) -> Option<String> {
    read_value(key, PCWSTR::null())
}

pub(crate) fn read_value(key: &str, name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    let to = Some(buffer.as_mut_ptr().cast());
    let key = HSTRING::from(key);
    check(unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, name, RRF_RT_REG_SZ, None, to, Some(&mut bytes)) }).ok()?;
    let text = String::from_utf16_lossy(&buffer[..bytes as usize / 2]);
    Some(text.trim_end_matches('\0').to_owned())
}

fn check(code: WIN32_ERROR) -> io::Result<()> {
    if code.is_ok() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code.0 as i32))
    }
}
