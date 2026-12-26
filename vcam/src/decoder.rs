//! 폰이 보낸 H.264를 NV12로 풂. Windows에 들어 있는 디코더를 씀.

use std::mem::ManuallyDrop;

use windows::core::{Interface, Result};
use windows::Win32::Foundation::E_UNEXPECTED;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;

use crate::layout;

pub struct Decoder {
    mft: IMFTransform,
    output: Output,
    frame: Vec<u8>,
}

/// 디코더가 내보내는 화면의 배치. 화면 크기가 바뀌면 다시 읽음.
#[derive(Default)]
struct Output {
    sample: Option<IMFSample>,
    pitch: usize,
    rows: usize,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl Decoder {
    pub fn new() -> Result<Decoder> {
        unsafe {
            // 다른 방식으로 이미 초기화한 스레드여도 됨.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let mft: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            // 프레임을 모으지 않고 하나 받으면 바로 하나 내보냄.
            mft.cast::<ICodecAPI>()?.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true))?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_MixedInterlaceOrProgressive.0 as u32)?;
            mft.SetInputType(0, &input, 0)?;
            let mut decoder = Decoder { mft, output: Output::default(), frame: Vec::new() };
            decoder.choose_output()?;
            decoder.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            decoder.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(decoder)
        }
    }

    /// 한 프레임 분량의 H.264를 넣음. 풀린 화면마다 `(가로, 세로, NV12)`로 `show`를 부름.
    pub fn decode(&mut self, h264: &[u8], mut show: impl FnMut(u32, u32, &[u8])) -> Result<()> {
        unsafe {
            let buffer = MFCreateMemoryBuffer(h264.len() as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            data.copy_from_nonoverlapping(h264.as_ptr(), h264.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(h264.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            match self.mft.ProcessInput(0, &sample, 0) {
                Err(e) if e.code() == MF_E_NOTACCEPTING => {
                    self.drain(&mut show)?;
                    self.mft.ProcessInput(0, &sample, 0)?;
                }
                other => other?,
            }
            self.drain(&mut show)
        }
    }

    unsafe fn drain(&mut self, show: &mut impl FnMut(u32, u32, &[u8])) -> Result<()> {
        loop {
            let sample = self.output.sample.clone().ok_or(E_UNEXPECTED)?;
            sample.GetBufferByIndex(0)?.SetCurrentLength(0)?;
            let mut out = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample.clone())), ..Default::default() }];
            let mut status = 0;
            let result = self.mft.ProcessOutput(0, &mut out, &mut status);
            let [out] = out;
            drop(ManuallyDrop::into_inner(out.pSample));
            drop(ManuallyDrop::into_inner(out.pEvents));
            match result {
                Ok(()) => self.emit(&sample, show)?,
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose_output()?,
                Err(e) => return Err(e),
            }
        }
    }

    unsafe fn choose_output(&mut self) -> Result<()> {
        let mut i = 0;
        let format = loop {
            let t = self.mft.GetOutputAvailableType(0, i)?;
            if t.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                break t;
            }
            i += 1;
        };
        self.mft.SetOutputType(0, &format, 0)?;
        let size = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (coded_width, rows) = ((size >> 32) as usize, size as u32 as usize);
        let mut o = Output {
            pitch: format.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(coded_width, |v| v as usize),
            rows,
            width: coded_width,
            height: rows,
            ..Default::default()
        };
        // 1080은 16의 배수가 아니라 1088로 나옴. 실제 화면 영역은 따로 적혀 있음.
        let mut area = MFVideoArea::default();
        let bytes = std::slice::from_raw_parts_mut((&raw mut area).cast::<u8>(), size_of::<MFVideoArea>());
        if format.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok() {
            o.left = area.OffsetX.value.max(0) as usize & !1;
            o.top = area.OffsetY.value.max(0) as usize & !1;
            o.width = area.Area.cx.max(0) as usize;
            o.height = area.Area.cy.max(0) as usize;
        }
        let sample = MFCreateSample()?;
        let len = self.mft.GetOutputStreamInfo(0)?.cbSize.max((o.pitch * o.rows * 3 / 2) as u32);
        sample.AddBuffer(&MFCreateMemoryBuffer(len)?)?;
        o.sample = Some(sample);
        self.output = o;
        Ok(())
    }

    unsafe fn emit(&mut self, sample: &IMFSample, show: &mut impl FnMut(u32, u32, &[u8])) -> Result<()> {
        let o = &self.output;
        let (width, height) = (o.width as u32, o.height as u32);
        if !layout::valid(width, height) || o.left + o.width > o.pitch || o.top + o.height > o.rows {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        let buffer = sample.GetBufferByIndex(0)?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut len))?;
        let src = std::slice::from_raw_parts(data, len as usize);
        self.frame.clear();
        if src.len() >= o.pitch * o.rows * 3 / 2 {
            let (luma, chroma) = src.split_at(o.pitch * o.rows);
            for (plane, top, height) in [(luma, o.top, o.height), (chroma, o.top / 2, o.height / 2)] {
                for row in plane.chunks_exact(o.pitch).skip(top).take(height) {
                    self.frame.extend_from_slice(&row[o.left..][..o.width]);
                }
            }
        }
        buffer.Unlock()?;
        if self.frame.len() == layout::nv12_len(width, height) {
            show(width, height, &self.frame);
        }
        Ok(())
    }
}
