//! Frame Server가 DLL에서 처음 만드는 객체. 카메라 설정을 담고 있다가 [`Source`]를 만들어 줌.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

use crate::camera::CLSID;
use crate::log::log;
use crate::source::{attributes, Source};

#[implement(IMFActivate)]
pub struct Activate {
    attributes: IMFAttributes,
    source: Mutex<Option<IMFMediaSource2>>,
}

// Media Foundation 객체는 어느 스레드에서나 쓸 수 있음.
unsafe impl Send for Activate {}
unsafe impl Sync for Activate {}

impl Activate {
    pub fn new() -> Result<Activate> {
        let attributes = attributes(2)?;
        unsafe {
            attributes.SetUINT32(&MF_VIRTUALCAMERA_PROVIDE_ASSOCIATED_CAMERA_SOURCES, 1)?;
            attributes.SetGUID(&MFT_TRANSFORM_CLSID_Attribute, &CLSID)?;
        }
        Ok(Activate { attributes, source: Mutex::new(None) })
    }
}

impl IMFActivate_Impl for Activate_Impl {
    fn ActivateObject(&self, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        let mut source = self.source.lock().unwrap();
        // 이미 종료된 카메라는 다시 쓸 수 없으므로 새로 만듦.
        let alive = source.as_ref().is_some_and(|s| unsafe { s.GetCharacteristics() }.is_ok());
        if !alive {
            let new = Source::create(&self.attributes);
            log!("카메라 만듦: {:?}", new.as_ref().err());
            *source = Some(new?);
        }
        unsafe { source.as_ref().unwrap().query(iid, object) }.ok()
    }

    fn ShutdownObject(&self) -> Result<()> {
        if let Some(source) = self.source.lock().unwrap().take() {
            let _ = unsafe { source.Shutdown() };
        }
        Ok(())
    }

    fn DetachObject(&self) -> Result<()> {
        self.source.lock().unwrap().take();
        Ok(())
    }
}

/// 안에 든 `IMFAttributes`의 같은 함수를 그대로 부름.
macro_rules! forward {
    ($self:ident, $name:ident($($arg:expr),*)) => {
        unsafe { (Interface::vtable(&$self.attributes).$name)($self.attributes.as_raw(), $($arg),*) }.ok()
    };
    ($self:ident, $name:ident($($arg:expr),*) -> $out:ty) => {{
        let mut out = <$out>::default();
        unsafe { (Interface::vtable(&$self.attributes).$name)($self.attributes.as_raw(), $($arg,)* &mut out) }.ok()?;
        Ok(out)
    }};
}

fn raw<T: Interface>(object: Ref<T>) -> *mut c_void {
    object.as_ref().map_or(std::ptr::null_mut(), |o| o.as_raw())
}

impl IMFAttributes_Impl for Activate_Impl {
    fn GetItem(&self, key: *const GUID, value: *mut PROPVARIANT) -> Result<()> {
        forward!(self, GetItem(key, value))
    }
    fn GetItemType(&self, key: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        forward!(self, GetItemType(key) -> MF_ATTRIBUTE_TYPE)
    }
    fn CompareItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<BOOL> {
        forward!(self, CompareItem(key, value) -> BOOL)
    }
    fn Compare(&self, other: Ref<IMFAttributes>, how: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> {
        forward!(self, Compare(raw::<IMFAttributes>(other), how) -> BOOL)
    }
    fn GetUINT32(&self, key: *const GUID) -> Result<u32> {
        forward!(self, GetUINT32(key) -> u32)
    }
    fn GetUINT64(&self, key: *const GUID) -> Result<u64> {
        forward!(self, GetUINT64(key) -> u64)
    }
    fn GetDouble(&self, key: *const GUID) -> Result<f64> {
        forward!(self, GetDouble(key) -> f64)
    }
    fn GetGUID(&self, key: *const GUID) -> Result<GUID> {
        forward!(self, GetGUID(key) -> GUID)
    }
    fn GetStringLength(&self, key: *const GUID) -> Result<u32> {
        forward!(self, GetStringLength(key) -> u32)
    }
    fn GetString(&self, key: *const GUID, text: PWSTR, capacity: u32, length: *mut u32) -> Result<()> {
        forward!(self, GetString(key, text, capacity, length))
    }
    fn GetAllocatedString(&self, key: *const GUID, text: *mut PWSTR, length: *mut u32) -> Result<()> {
        forward!(self, GetAllocatedString(key, text, length))
    }
    fn GetBlobSize(&self, key: *const GUID) -> Result<u32> {
        forward!(self, GetBlobSize(key) -> u32)
    }
    fn GetBlob(&self, key: *const GUID, data: *mut u8, size: u32, written: *mut u32) -> Result<()> {
        forward!(self, GetBlob(key, data, size, written))
    }
    fn GetAllocatedBlob(&self, key: *const GUID, data: *mut *mut u8, size: *mut u32) -> Result<()> {
        forward!(self, GetAllocatedBlob(key, data, size))
    }
    fn GetUnknown(&self, key: *const GUID, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        forward!(self, GetUnknown(key, iid, object))
    }
    fn SetItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<()> {
        forward!(self, SetItem(key, value))
    }
    fn DeleteItem(&self, key: *const GUID) -> Result<()> {
        forward!(self, DeleteItem(key))
    }
    fn DeleteAllItems(&self) -> Result<()> {
        forward!(self, DeleteAllItems())
    }
    fn SetUINT32(&self, key: *const GUID, value: u32) -> Result<()> {
        forward!(self, SetUINT32(key, value))
    }
    fn SetUINT64(&self, key: *const GUID, value: u64) -> Result<()> {
        forward!(self, SetUINT64(key, value))
    }
    fn SetDouble(&self, key: *const GUID, value: f64) -> Result<()> {
        forward!(self, SetDouble(key, value))
    }
    fn SetGUID(&self, key: *const GUID, value: *const GUID) -> Result<()> {
        forward!(self, SetGUID(key, value))
    }
    fn SetString(&self, key: *const GUID, text: &PCWSTR) -> Result<()> {
        forward!(self, SetString(key, *text))
    }
    fn SetBlob(&self, key: *const GUID, data: *const u8, size: u32) -> Result<()> {
        forward!(self, SetBlob(key, data, size))
    }
    fn SetUnknown(&self, key: *const GUID, value: Ref<IUnknown>) -> Result<()> {
        forward!(self, SetUnknown(key, raw::<IUnknown>(value)))
    }
    fn LockStore(&self) -> Result<()> {
        forward!(self, LockStore())
    }
    fn UnlockStore(&self) -> Result<()> {
        forward!(self, UnlockStore())
    }
    fn GetCount(&self) -> Result<u32> {
        forward!(self, GetCount() -> u32)
    }
    fn GetItemByIndex(&self, index: u32, pguidkey: *mut GUID, value: *mut PROPVARIANT) -> Result<()> {
        forward!(self, GetItemByIndex(index, pguidkey, value))
    }
    fn CopyAllItems(&self, to: Ref<IMFAttributes>) -> Result<()> {
        forward!(self, CopyAllItems(raw::<IMFAttributes>(to)))
    }
}
