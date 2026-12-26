//! `adb`에는 보이지 않지만 USB로 꽂혀 있는 폰을 찾음. USB 디버깅이 꺼진 폰을 알아보는 데 씀.

/// 파일 전송 장치로 보이는 폰의 이름. 카메라처럼 폰이 아닌 장치일 수도 있음.
#[cfg(not(windows))]
pub fn phone() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn phone() -> Option<String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows::Win32::Devices::Properties::{DEVPKEY_Device_FriendlyName, DEVPKEY_NAME, DEVPROPTYPE};

    // Windows가 폰과 카메라에 쓰는 '휴대용 장치' 분류.
    const PORTABLE: PCWSTR = w!("{eec5ad98-8080-425f-922a-dabf3de3f69a}");
    const FLAGS: u32 = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;

    let mut len = 0;
    let mut ids = Vec::new();
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, PORTABLE, FLAGS) != CR_SUCCESS {
            return None;
        }
        ids.resize(len as usize, 0u16);
        if CM_Get_Device_ID_ListW(PORTABLE, &mut ids, FLAGS) != CR_SUCCESS {
            return None;
        }
    }
    let name = |id: &str| {
        let mut node = 0;
        let id = HSTRING::from(id);
        if unsafe { CM_Locate_DevNodeW(&mut node, &id, CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
            return None;
        }
        [DEVPKEY_Device_FriendlyName, DEVPKEY_NAME].iter().find_map(|key| {
            let mut text = [0u16; 256];
            let mut kind = DEVPROPTYPE::default();
            let mut bytes = size_of_val(&text) as u32;
            let to = Some(text.as_mut_ptr().cast());
            let result = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, to, &mut bytes, 0) };
            let text = String::from_utf16_lossy(&text[..bytes as usize / 2]);
            let text = text.trim_end_matches('\0').trim();
            (result == CR_SUCCESS && !text.is_empty()).then(|| text.to_owned())
        })
    };
    // USB 메모리도 같은 분류에 들어 있지만 번호가 `USB\`로 시작하지 않음.
    String::from_utf16_lossy(&ids).split('\0').filter(|id| id.starts_with("USB\\VID_")).find_map(name)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn asking_windows_never_fails() {
        super::phone();
    }
}
