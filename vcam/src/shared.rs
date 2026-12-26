//! DLL과 PC 도구가 함께 쓰는 메모리와 새 프레임 신호.
//!
//! `Global\` 이름은 서비스나 관리자만 만들 수 있으므로 DLL이 만들고 PC 도구는 열기만 함.

use std::time::Duration;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;

use crate::layout::{Frames, SIZE};

const MEMORY: PCWSTR = w!("Global\\Clampcam.Frames.1");
const SIGNAL: PCWSTR = w!("Global\\Clampcam.NewFrame.1");

/// 서비스는 모든 권한, 이 PC에 로그인한 사용자는 메모리 읽기/쓰기와 신호 보내기만.
const MEMORY_ACCESS: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;0x0006;;;IU)");
const SIGNAL_ACCESS: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;0x0002;;;IU)");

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
    pub fn create() -> Result<Shared> {
        unsafe {
            let memory = with_access(MEMORY_ACCESS, |a| {
                CreateFileMappingW(INVALID_HANDLE_VALUE, Some(a), PAGE_READWRITE, 0, SIZE as u32, MEMORY)
            })?;
            let memory = Handle(memory);
            let signal = with_access(SIGNAL_ACCESS, |a| CreateEventW(Some(a), false, false, SIGNAL))?;
            Shared::map(memory, Handle(signal))
        }
    }

    /// PC 도구에서 씀. 카메라를 쓰는 앱이 아직 없으면 실패함.
    pub fn open() -> Result<Shared> {
        unsafe {
            let memory = Handle(OpenFileMappingW((FILE_MAP_READ | FILE_MAP_WRITE).0, false, MEMORY)?);
            let signal = Handle(OpenEventW(EVENT_MODIFY_STATE, false, SIGNAL)?);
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

unsafe fn with_access<T>(sddl: PCWSTR, f: impl FnOnce(*const SECURITY_ATTRIBUTES) -> Result<T>) -> Result<T> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &mut descriptor, None)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let result = f(&attributes);
    windows::Win32::Foundation::LocalFree(Some(HLOCAL(descriptor.0)));
    result
}
