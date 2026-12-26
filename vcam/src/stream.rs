//! 앱이 프레임을 요청하면 공유 메모리의 최신 프레임으로 답함.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{implement, w, IUnknown, Interface, Ref, Result, GUID, HRESULT};
use windows::Win32::Foundation::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;

use crate::log::log;
use crate::pace::{Next, Pace};
use crate::scale::Target;
use crate::shared::{Owner, Shared, Timer};
use crate::source::{attributes, event_queue, no_controls};

pub const STREAM_ID: u32 = 0;

#[implement(IMFMediaStream2, IKsControl)]
pub struct Stream {
    pub attributes: IMFAttributes,
    events: IMFMediaEventQueue,
    descriptor: IMFStreamDescriptor,
    owner: Option<Owner>,
    state: Mutex<State>,
}

// Media Foundation 객체는 어느 스레드에서나 쓸 수 있음.
unsafe impl Send for Stream {}
unsafe impl Sync for Stream {}

#[derive(Default)]
struct State {
    /// 종료하면 `None`. 서로 가리키는 고리는 종료할 때 끊어짐.
    source: Option<IMFMediaSource>,
    allocator: Option<IMFVideoSampleAllocator>,
    format: Option<IMFMediaType>,
    worker: Option<Worker>,
    paused: bool,
}

impl Stream {
    pub fn new(descriptor: IMFStreamDescriptor, owner: Option<Owner>) -> Result<Stream> {
        let attributes = attributes(4)?;
        unsafe {
            for a in [&attributes, &descriptor.cast()?] {
                a.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
                a.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, STREAM_ID)?;
                a.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
                a.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color.0 as u32)?;
            }
            Ok(Stream {
                attributes,
                events: MFCreateEventQueue()?,
                descriptor,
                owner,
                state: Default::default(),
            })
        }
    }

    pub fn attach(&self, source: IMFMediaSource) {
        self.state.lock().unwrap().source = Some(source);
    }

    pub fn set_allocator(&self, allocator: IMFVideoSampleAllocator) {
        self.state.lock().unwrap().allocator = Some(allocator);
    }

    pub fn set_format(&self, format: &IMFMediaType) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        state.format = Some(format.clone());
        if state.worker.is_some() {
            self.run(&mut state)?;
        }
        Ok(())
    }

    pub fn start(&self, format: &IMFMediaType, at: &PROPVARIANT) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        state.format = Some(format.clone());
        self.run(&mut state)?;
        unsafe { self.events.QueueEventParamVar(MEStreamStarted.0 as u32, &GUID::zeroed(), S_OK, at) }
    }

    pub fn stop(&self) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let Some(worker) = state.worker.take() else { return Ok(()) };
        drop(worker);
        state.paused = false;
        log!("영상 멈춤");
        unsafe {
            if let Some(allocator) = &state.allocator {
                let _ = allocator.UninitializeSampleAllocator();
            }
            let now = PROPVARIANT::from(MFGetSystemTime());
            self.events.QueueEventParamVar(MEStreamStopped.0 as u32, &GUID::zeroed(), S_OK, &now)
        }
    }

    pub fn shutdown(&self) {
        let _ = self.stop();
        *self.state.lock().unwrap() = State::default();
        let _ = unsafe { self.events.Shutdown() };
    }

    /// 지금 형식으로 일하는 스레드를 새로 시작함.
    fn run(&self, state: &mut State) -> Result<()> {
        state.worker = None;
        let format = state.format.as_ref().ok_or(MF_E_INVALIDMEDIATYPE)?;
        let pair = |key| unsafe { format.GetUINT64(key) }.map(|v| ((v >> 32) as u32, v as u32));
        let (width, height) = pair(&MF_MT_FRAME_SIZE)?;
        let (num, den) = pair(&MF_MT_FRAME_RATE)?;
        let allocator = match &state.allocator {
            Some(a) => a.clone(),
            None => unsafe {
                let mut a = std::ptr::null_mut();
                MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocator::IID, &mut a)?;
                state.allocator.insert(IMFVideoSampleAllocator::from_raw(a)).clone()
            },
        };
        unsafe {
            let _ = allocator.UninitializeSampleAllocator();
            allocator.InitializeSampleAllocator(10, format)?;
        }
        let fps = (num / den.max(1)).max(1);
        log!("영상 시작: {width}x{height} {fps}fps");
        state.paused = false;
        state.worker = Some(Worker::start(Job {
            events: self.events.clone(),
            // Windows는 카메라를 켤 때 이 DLL을 PC 도구 안에서도 불러옴. 거기서는 공유 메모리를 만들
            // 권한이 없으므로, 서비스가 영상을 시작할 때 만듦.
            shared: Shared::create(self.owner.as_ref().ok_or(E_ACCESSDENIED)?)?,
            timer: Timer::new()?,
            allocator,
            size: (width as usize, height as usize),
            fps,
        })?);
        Ok(())
    }
}

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.state.lock().unwrap().source.clone().ok_or_else(|| MF_E_SHUTDOWN.into())
    }

    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.descriptor.clone())
    }

    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        let state = self.state.lock().unwrap();
        match &state.worker {
            _ if state.source.is_none() => Err(MF_E_SHUTDOWN.into()),
            Some(worker) if !state.paused => {
                worker.queue.push(token.cloned());
                Ok(())
            }
            _ => Err(MF_E_INVALIDREQUEST.into()),
        }
    }
}

impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, value: MF_STREAM_STATE) -> Result<()> {
        log!("상태 바꾸기: {}", value.0);
        match value {
            MF_STREAM_STATE_RUNNING => {
                let mut state = self.state.lock().unwrap();
                if state.worker.is_some() {
                    state.paused = false;
                    return Ok(());
                }
                self.run(&mut state)
            }
            MF_STREAM_STATE_PAUSED => {
                let mut state = self.state.lock().unwrap();
                if state.worker.is_none() {
                    return Err(MF_E_INVALID_STATE_TRANSITION.into());
                }
                state.paused = true;
                Ok(())
            }
            MF_STREAM_STATE_STOPPED => self.stop(),
            _ => Err(MF_E_INVALID_STATE_TRANSITION.into()),
        }
    }

    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        let state = self.state.lock().unwrap();
        Ok(match state.worker {
            None => MF_STREAM_STATE_STOPPED,
            Some(_) if state.paused => MF_STREAM_STATE_PAUSED,
            Some(_) => MF_STREAM_STATE_RUNNING,
        })
    }
}

no_controls!(Stream_Impl);
event_queue!(Stream_Impl);

/// 앱의 요청을 처리하는 스레드. 버리면 멈출 때까지 기다림.
struct Worker {
    queue: Arc<Queue>,
    thread: Option<JoinHandle<()>>,
}

struct Job {
    events: IMFMediaEventQueue,
    shared: Shared,
    timer: Timer,
    allocator: IMFVideoSampleAllocator,
    size: (usize, usize),
    fps: u32,
}

// 안에 든 Media Foundation 객체는 어느 스레드에서나 쓸 수 있음.
unsafe impl Send for Job {}

#[derive(Default)]
struct Queue {
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

#[derive(Default)]
struct Waiting {
    requests: VecDeque<Option<IUnknown>>,
    closed: bool,
}

unsafe impl Send for Waiting {}

impl Queue {
    fn push(&self, token: Option<IUnknown>) {
        self.waiting.lock().unwrap().requests.push_back(token);
        self.changed.notify_one();
    }

    /// 닫히면 `None`.
    fn pop(&self) -> Option<Option<IUnknown>> {
        let mut w = self.changed.wait_while(self.waiting.lock().unwrap(), |w| !w.closed && w.requests.is_empty()).unwrap();
        if w.closed {
            return None;
        }
        w.requests.pop_front()
    }

    fn closed(&self) -> bool {
        self.waiting.lock().unwrap().closed
    }
}

impl Worker {
    fn start(job: Job) -> Result<Worker> {
        let queue = Arc::new(Queue::default());
        let thread = std::thread::Builder::new()
            .name("clampcam".into())
            .spawn({
                let queue = queue.clone();
                move || job.run(&queue)
            })
            .map_err(|_| windows::core::Error::from(E_OUTOFMEMORY))?;
        Ok(Worker { queue, thread: Some(thread) })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.queue.waiting.lock().unwrap().closed = true;
        self.queue.changed.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Job {
    fn run(&self, queue: &Queue) {
        // PC가 바빠도 제때 돌게 함.
        let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Capture"), &mut 0) };
        let now = || unsafe { MFGetSystemTime() } / 10;
        let mut pace = Pace::new(self.fps, now());
        while let Some(token) = queue.pop() {
            let blank = loop {
                let (latest, still) = self.shared.frames().peek();
                match pace.next(now(), latest, still) {
                    Next::Wait(until) => {
                        // 신호를 다른 쪽이 가져갔을 수 있으므로 8ms마다 직접 확인함.
                        let left = (until - now()).clamp(100, 8_000) as u64;
                        self.shared.wait(&self.timer, Duration::from_micros(left));
                        if queue.closed() {
                            return;
                        }
                    }
                    Next::Frame => break false,
                    Next::Blank => break true,
                }
            };
            let sent = self.sample(queue, blank).and_then(|sample| unsafe {
                if let Some(token) = &token {
                    sample.SetUnknown(&MFSampleExtension_Token, token)?;
                }
                self.events.QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &sample)
            });
            if let Err(e) = sent {
                if queue.closed() {
                    return;
                }
                log!("프레임을 줄 수 없음: {e}");
                let _ = unsafe {
                    self.events.QueueEventParamVar(MEError.0 as u32, &GUID::zeroed(), e.code(), &PROPVARIANT::default())
                };
                return;
            }
        }
    }

    fn sample(&self, queue: &Queue, blank: bool) -> Result<IMFSample> {
        unsafe {
            // 앱이 샘플을 모두 쥐고 있으면 돌려줄 때까지 기다림.
            let sample = loop {
                match self.allocator.AllocateSample() {
                    Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY && !queue.closed() => {
                        std::thread::sleep(Duration::from_millis(3))
                    }
                    other => break other?,
                }
            };
            self.fill(&sample.GetBufferByIndex(0)?, blank)?;
            sample.SetSampleTime(MFGetSystemTime())?;
            sample.SetSampleDuration(10_000_000 / i64::from(self.fps))?;
            Ok(sample)
        }
    }

    fn fill(&self, buffer: &IMFMediaBuffer, blank: bool) -> Result<()> {
        let (width, height) = self.size;
        let buffer: IMF2DBuffer2 = buffer.cast()?;
        let (mut top, mut pitch, mut start, mut len) = (std::ptr::null_mut(), 0, std::ptr::null_mut(), 0);
        unsafe { buffer.Lock2DSize(MF2DBuffer_LockFlags_Write, &mut top, &mut pitch, &mut start, &mut len)? };
        let needed = Target::len_needed(pitch.max(0) as usize, height);
        let result = if pitch < width as i32 || (len as usize) < needed {
            Err(MF_E_BUFFERTOOSMALL.into())
        } else {
            let data = unsafe { std::slice::from_raw_parts_mut(top, needed) };
            let mut target = Target { data, pitch: pitch as usize, width, height };
            let mut draw = |info: crate::layout::Info, nv12: &[u8]| target.draw(nv12, info.width as usize, info.height as usize);
            if blank || self.shared.frames().read(&mut draw).is_none() {
                target.clear();
            }
            Ok(())
        };
        unsafe { buffer.Unlock2D()? };
        result
    }
}
