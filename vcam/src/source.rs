//! 가상 카메라의 본체. 영상 스트림 하나를 가짐.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::core::{implement, w, ComObject, IUnknown, Interface, Ref, Result, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

use crate::camera::OWNER;
use crate::log::log;
use crate::shared::Owner;
use crate::stream::{Stream, STREAM_ID};

/// 앱이 고를 수 있는 형식. 첫 번째가 기본값.
const FORMATS: [(u32, u32, u32); 5] =
    [(1920, 1080, 30), (1280, 720, 30), (640, 360, 30), (1920, 1080, 60), (1280, 720, 60)];

#[implement(IMFMediaSource2, IMFGetService, IKsControl, IMFSampleAllocatorControl)]
pub struct Source {
    attributes: IMFAttributes,
    events: IMFMediaEventQueue,
    descriptor: IMFPresentationDescriptor,
    state: Mutex<State>,
}

// Media Foundation 객체는 어느 스레드에서나 쓸 수 있음.
unsafe impl Send for Source {}
unsafe impl Sync for Source {}

struct State {
    /// 종료하면 `None`.
    stream: Option<ComObject<Stream>>,
    started_before: bool,
}

pub fn attributes(capacity: u32) -> Result<IMFAttributes> {
    let mut a = None;
    unsafe { MFCreateAttributes(&mut a, capacity)? };
    a.ok_or_else(|| E_UNEXPECTED.into())
}

impl Source {
    /// `activate`의 설정을 물려받은 카메라.
    pub fn create(activate: &IMFAttributes) -> Result<IMFMediaSource2> {
        unsafe {
            let types = FORMATS.iter().map(|&f| media_type(f).map(Some)).collect::<Result<Vec<_>>>()?;
            let stream_descriptor = MFCreateStreamDescriptor(STREAM_ID, &types)?;
            stream_descriptor.GetMediaTypeHandler()?.SetCurrentMediaType(types[0].as_ref())?;
            let descriptor = MFCreatePresentationDescriptor(Some(&[Some(stream_descriptor.clone())]))?;
            descriptor.SelectStream(0)?;

            let attributes = attributes(4)?;
            activate.CopyAllItems(&attributes)?;
            attributes.SetUnknown(&MF_DEVICEMFT_SENSORPROFILE_COLLECTION, &profiles()?)?;

            let stream = ComObject::new(Stream::new(stream_descriptor, owner(activate))?);
            let source = ComObject::new(Source {
                attributes,
                events: MFCreateEventQueue()?,
                descriptor,
                state: Mutex::new(State { stream: Some(stream.clone()), started_before: false }),
            });
            let source: IMFMediaSource2 = source.to_interface();
            stream.attach(source.cast()?);
            Ok(source)
        }
    }

    fn stream(&self) -> Result<ComObject<Stream>> {
        self.state.lock().unwrap().stream.clone().ok_or_else(|| MF_E_SHUTDOWN.into())
    }

    fn stream_with_id(&self, id: u32) -> Result<ComObject<Stream>> {
        let stream = self.stream()?;
        if id == STREAM_ID {
            Ok(stream)
        } else {
            Err(MF_E_INVALIDSTREAMNUMBER.into())
        }
    }
}

/// 카메라를 켠 사용자. PC 도구가 아닌 프로그램이 만들었으면 없음.
fn owner(activate: &IMFAttributes) -> Option<Owner> {
    let mut text = [0u16; 200];
    let mut len = 0;
    unsafe { activate.GetString(&OWNER, &mut text, Some(&mut len)) }.ok()?;
    Owner::parse(&String::from_utf16_lossy(text.get(..len as usize)?))
}

fn media_type((width, height, fps): (u32, u32, u32)) -> Result<IMFMediaType> {
    let pair = |a: u32, b: u32| u64::from(a) << 32 | u64::from(b);
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
        t.SetUINT32(&MF_MT_SAMPLE_SIZE, width * height * 3 / 2)?;
        t.SetUINT32(&MF_MT_AVG_BITRATE, width * height * 12 * fps)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

/// 60fps 형식을 아는 앱에만 보이게 나눔.
fn profiles() -> Result<IMFSensorProfileCollection> {
    let profile = |kind: &GUID, filter: PCWSTR| unsafe {
        let p = MFCreateSensorProfile(kind, 0, PCWSTR::null())?;
        p.AddProfileFilter(STREAM_ID, filter)?;
        Ok::<_, windows::core::Error>(p)
    };
    unsafe {
        let all = MFCreateSensorProfileCollection()?;
        all.AddProfile(&profile(&KSCAMERAPROFILE_Legacy, w!("((RES==;FRT<=30,1;SUT==))"))?)?;
        all.AddProfile(&profile(&KSCAMERAPROFILE_HighFrameRate, w!("((RES==;FRT>=60,1;SUT==))"))?)?;
        Ok(all)
    }
}

impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        self.stream()?;
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }

    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        self.stream()?;
        unsafe { self.descriptor.Clone() }
    }

    fn Start(
        &self,
        wanted: Ref<IMFPresentationDescriptor>,
        time_format: *const GUID,
        _position: *const PROPVARIANT,
    ) -> Result<()> {
        log!("시작 요청");
        unsafe {
            if time_format.as_ref().is_some_and(|f| *f != GUID::zeroed()) {
                return Err(MF_E_UNSUPPORTED_TIME_FORMAT.into());
            }
            let stream = self.stream()?;
            let (mut selected, mut descriptor) = (false.into(), None);
            wanted.ok()?.GetStreamDescriptorByIndex(0, &mut selected, &mut descriptor)?;
            let start = PROPVARIANT::from(MFGetSystemTime());
            if selected.as_bool() {
                let descriptor: IMFStreamDescriptor = descriptor.ok_or(E_UNEXPECTED)?;
                let format = descriptor.GetMediaTypeHandler()?.GetCurrentMediaType()?;
                let again = std::mem::replace(&mut self.state.lock().unwrap().started_before, true);
                let event = if again { MEUpdatedStream } else { MENewStream };
                let object: IUnknown = stream.to_interface();
                self.events.QueueEventParamUnk(event.0 as u32, &GUID::zeroed(), S_OK, &object)?;
                stream.start(&format, &start)?;
            } else {
                stream.stop()?;
            }
            self.events.QueueEventParamVar(MESourceStarted.0 as u32, &GUID::zeroed(), S_OK, &start)
        }
    }

    fn Stop(&self) -> Result<()> {
        log!("멈춤 요청");
        self.stream()?.stop()?;
        let now = PROPVARIANT::from(unsafe { MFGetSystemTime() });
        unsafe { self.events.QueueEventParamVar(MESourceStopped.0 as u32, &GUID::zeroed(), S_OK, &now) }
    }

    fn Pause(&self) -> Result<()> {
        log!("일시 정지 요청");
        Err(MF_E_INVALID_STATE_TRANSITION.into())
    }

    fn Shutdown(&self) -> Result<()> {
        let stream = self.state.lock().unwrap().stream.take().ok_or(MF_E_SHUTDOWN)?;
        log!("카메라 닫음");
        stream.shutdown();
        unsafe { self.events.Shutdown() }
    }
}

impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        self.stream()?;
        Ok(self.attributes.clone())
    }

    fn GetStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        Ok(self.stream_with_id(id)?.attributes.clone())
    }

    /// 프레임을 CPU 메모리에 쓰므로 쓰지 않음. 반환값은 무시됨.
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IMFMediaSource2_Impl for Source_Impl {
    fn SetMediaType(&self, id: u32, format: Ref<IMFMediaType>) -> Result<()> {
        self.stream_with_id(id)?.set_format(format.ok()?)
    }
}

impl IMFSampleAllocatorControl_Impl for Source_Impl {
    fn SetDefaultAllocator(&self, id: u32, allocator: Ref<IUnknown>) -> Result<()> {
        self.stream_with_id(id)?.set_allocator(allocator.ok()?.cast()?);
        Ok(())
    }

    fn GetAllocatorUsage(&self, id: u32, input: *mut u32, usage: *mut MFSampleAllocatorUsage) -> Result<()> {
        self.stream_with_id(id)?;
        if input.is_null() || usage.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *input = id;
            *usage = MFSampleAllocatorUsage_UsesProvidedAllocator;
        }
        Ok(())
    }
}

impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if !object.is_null() {
            unsafe { *object = std::ptr::null_mut() };
        }
        Err(MF_E_UNSUPPORTED_SERVICE.into())
    }
}

/// 지원하는 카메라 조절 항목이 없음. 밝기와 초점은 폰에서 조절함.
pub fn no_control() -> Result<()> {
    Err(ERROR_SET_NOT_FOUND.to_hresult().into())
}

macro_rules! no_controls {
    ($name:ty) => {
        impl IKsControl_Impl for $name {
            fn KsProperty(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> {
                crate::source::no_control()
            }
            fn KsMethod(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> {
                crate::source::no_control()
            }
            fn KsEvent(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> {
                crate::source::no_control()
            }
        }
    };
}
pub(crate) use no_controls;

/// 이벤트 함수는 모두 `events`로 넘김.
macro_rules! event_queue {
    ($name:ty) => {
        impl IMFMediaEventGenerator_Impl for $name {
            fn GetEvent(&self, flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
                unsafe { self.events.GetEvent(flags.0) }
            }
            fn BeginGetEvent(&self, callback: Ref<IMFAsyncCallback>, state: Ref<IUnknown>) -> Result<()> {
                unsafe { self.events.BeginGetEvent(callback.as_ref(), state.as_ref()) }
            }
            fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                unsafe { self.events.EndGetEvent(result.as_ref()) }
            }
            fn QueueEvent(&self, kind: u32, extended: *const GUID, status: HRESULT, value: *const PROPVARIANT) -> Result<()> {
                unsafe { self.events.QueueEventParamVar(kind, extended, status, value) }
            }
        }
    };
}
pub(crate) use event_queue;

no_controls!(Source_Impl);
event_queue!(Source_Impl);
