//! 카메라를 Windows에 보이게 함.

use std::os::windows::io::{FromRawHandle, OwnedHandle};

use windows::core::{w, Result, BOOL, GUID, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
};

use crate::shared::Owner;

/// DLL이 만드는 카메라의 고유 번호.
pub const CLSID: GUID = GUID::from_u128(0x97209321_bb20_48c2_a2e9_c74dbbb23ea4);

/// 카메라를 켠 사용자의 SID를 DLL에 알리는 속성.
pub const OWNER: GUID = GUID::from_u128(0x134e1667_2dcb_4859_afec_2857b96cee1b);

pub fn clsid_text() -> String {
    format!("{{{CLSID:?}}}")
}

/// 켜 둔 가상 카메라. 버리거나 프로그램이 끝나면 앱의 카메라 목록에서 사라짐.
pub struct Camera {
    camera: IMFVirtualCamera,
    _only_one: OwnedHandle,
}

impl Camera {
    /// 이미 켜져 있으면 `ERROR_ALREADY_EXISTS`, Windows 설정에서 카메라를 꺼 두었으면 `E_ACCESSDENIED`.
    pub fn start(owner: &Owner) -> Result<Camera> {
        unsafe {
            let only_one = OwnedHandle::from_raw_handle(CreateMutexW(None, false, w!("Local\\Clampcam.Camera"))?.0);
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Err(ERROR_ALREADY_EXISTS.to_hresult().into());
            }
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let camera = MFCreateVirtualCamera(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_Session,
                MFVirtualCameraAccess_CurrentUser,
                &HSTRING::from(crate::NAME),
                &HSTRING::from(clsid_text()),
                None,
            )?;
            let camera = Camera { camera, _only_one: only_one };
            // PC가 바빠도 영상이 밀리지 않게 함.
            let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
            camera.camera.SetString(&OWNER, &HSTRING::from(owner.as_str()))?;
            camera.camera.Start(None)?;
            Ok(camera)
        }
    }

    /// 이 Windows에서 쓸 수 있는지. Windows 11부터 가능함.
    pub fn supported() -> bool {
        unsafe { MFIsVirtualCameraTypeSupported(MFVirtualCameraType_SoftwareCameraSource) }
            .unwrap_or(BOOL(0))
            .as_bool()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = self.camera.Remove();
            let _ = self.camera.Shutdown();
        }
    }
}
