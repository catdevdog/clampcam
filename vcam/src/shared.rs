//! DLL과 PC 도구가 함께 쓰는 메모리와 새 프레임 신호.
//!
//! `Global\` 이름은 서비스나 관리자만 만들 수 있으므로 DLL이 만들고 PC 도구는 열기만 함.

use std::time::Duration;

use windows::core::{Result, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, E_UNEXPECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;

use crate::layout::{Frames, SIZE};

/// 카메라를 켠 사용자의 SID. 같은 PC의 다른 사용자는 영상을 볼 수 없음.
#[derive(Clone)]
pub struct Owner(String);

impl Owner {
    /// 이 프로그램을 실행한 사용자.
    pub fn current() -> Result<Owner> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let token = Handle(token);
            // 정렬을 맞추려고 u64로 받음. SID는 68바이트를 넘지 않음.
            let mut user = [0u64; 32];
            let mut len = 0;
            let to = Some(user.as_mut_ptr().cast());
            GetTokenInformation(token.0, TokenUser, to, size_of_val(&user) as u32, &mut len)?;
            let mut text = PWSTR::null();
            ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)?;
            let sid = text.to_string();
            LocalFree(Some(HLOCAL(text.0.cast())));
            Ok(Owner(sid.map_err(|_| E_UNEXPECTED)?))
        }
    }

    /// 다른 프로그램이 준 값이므로 SID 모양인지 확인함.
    pub fn parse(text: &str) -> Option<Owner> {
        let digits = text.strip_prefix("S-1-")?;
        let ok = (1..180).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        ok.then(|| Owner(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn name(&self, object: &str) -> HSTRING {
        format!("Global\\Clampcam.{object}.1.{}", self.0).into()
    }

    /// 서비스는 모든 권한, 사용자는 `rights`만.
    fn access(&self, rights: &str) -> HSTRING {
        format!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;{rights};;;{})", self.0).into()
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Shared {
    frames: Frames,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    signal: Handle,
    _memory: Handle,
}

unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    /// DLL에서 씀. 이미 있으면 같은 것을 엶.
    pub fn create(owner: &Owner) -> Result<Shared> {
        unsafe {
            // 읽기와 쓰기.
            let memory = with_access(&owner.access("0x0006"), |a| {
                CreateFileMappingW(INVALID_HANDLE_VALUE, Some(a), PAGE_READWRITE, 0, SIZE as u32, &owner.name("Frames"))
            })?;
            let memory = Handle(memory);
            // 신호 보내기.
            let signal =
                with_access(&owner.access("0x0002"), |a| CreateEventW(Some(a), false, false, &owner.name("NewFrame")))?;
            Shared::map(memory, Handle(signal))
        }
    }

    /// PC 도구에서 씀. 카메라를 쓰는 앱이 아직 없으면 실패함.
    pub fn open(owner: &Owner) -> Result<Shared> {
        unsafe {
            let memory = Handle(OpenFileMappingW((FILE_MAP_READ | FILE_MAP_WRITE).0, false, &owner.name("Frames"))?);
            let signal = Handle(OpenEventW(EVENT_MODIFY_STATE, false, &owner.name("NewFrame"))?);
            Shared::map(memory, signal)
        }
    }

    unsafe fn map(memory: Handle, signal: Handle) -> Result<Shared> {
        let view = MapViewOfFile(memory.0, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, SIZE);
        if view.Value.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(Shared { frames: Frames::new(view.Value.cast()), view, signal, _memory: memory })
    }

    pub fn frames(&self) -> &Frames {
        &self.frames
    }

    /// 프레임을 쓰고 기다리는 쪽을 깨움.
    pub fn write(&self, width: u32, height: u32, still: bool, nv12: &[u8]) {
        self.frames.write(width, height, still, nv12);
        let _ = unsafe { SetEvent(self.signal.0) };
    }

    /// 새 프레임 신호를 기다림. 신호는 하나만 깨우므로, 부르는 쪽은 짧게 기다리고 다시 확인해야 함.
    pub fn wait(&self, timer: &Timer, limit: Duration) {
        unsafe {
            let due = -(limit.as_nanos() as i64 / 100).max(1);
            if SetWaitableTimer(timer.0 .0, &due, 0, None, None, false).is_ok() {
                WaitForMultipleObjects(&[self.signal.0, timer.0 .0], false, 100);
            } else {
                WaitForSingleObject(self.signal.0, 1);
            }
        }
    }
}

/// 1ms보다 정밀한 타이머. 보통의 대기 함수는 15ms까지 늦어짐.
pub struct Timer(Handle);

unsafe impl Send for Timer {}

impl Timer {
    pub fn new() -> Result<Timer> {
        let access = TIMER_ALL_ACCESS.0;
        unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, access) }.map(Handle).map(Timer)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = unsafe { UnmapViewOfFile(self.view) };
    }
}

unsafe fn with_access<T>(sddl: &HSTRING, f: impl FnOnce(*const SECURITY_ATTRIBUTES) -> Result<T>) -> Result<T> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &mut descriptor, None)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let result = f(&attributes);
    LocalFree(Some(HLOCAL(descriptor.0)));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_accepts_only_a_sid() {
        let me = Owner::current().unwrap();
        assert_eq!(Owner::parse(me.as_str()).unwrap().as_str(), me.as_str());
        for bad in ["", "S-1-", "WD", "S-1-5-21)(A;;GA;;;WD", "S-1-5-4\\..\\x"] {
            assert!(Owner::parse(bad).is_none(), "{bad}");
        }
    }
}
