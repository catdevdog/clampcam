//! 다른 앱처럼 Windows 카메라 목록에서 Clampcam을 찾아 프레임을 읽음. 시험에 씀.
//!
//! 사용: capture <가로> <세로> <fps> <초> <결과 파일> [shared]
//!
//! `shared`를 붙이면 다른 앱과 함께 쓰는 방식으로 엶.
//!
//! 표준 출력에 앱에 보이는 카메라와 형식을, 결과 파일에 프레임마다 받은 시각과 화면 값을 씀.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    imp::main()
}

#[cfg(windows)]
mod imp {
    use std::io::Write;
    use std::time::{Duration, Instant};

    use windows::core::{w, Result, PWSTR};
    use windows::Win32::Media::DirectShow::ICreateDevEnum;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    use windows::Win32::System::Variant::VARIANT;

    pub fn main() -> Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let number = |i: usize| args[i].parse::<u32>().unwrap();
        let (width, height, fps, seconds) = (number(0), number(1), number(2), number(3));
        let mut out = std::fs::File::create(&args[4]).unwrap();
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            println!("비트 수: {}", usize::BITS);
            let (began, list) = (Instant::now(), direct_show()?);
            println!("DirectShow 목록: {} ({}ms)", list.join(", "), began.elapsed().as_millis());
            let reader = open(width, height, fps, args.get(5).is_some())?;
            let mut first = None;
            let began = Instant::now();
            while first.is_none_or(|f: Instant| f.elapsed() < Duration::from_secs(seconds.into())) {
                let (mut flags, mut sample) = (0, None);
                let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                    println!("중단됨: {flags:#x}");
                    std::process::exit(1);
                }
                let Some(sample) = sample else { continue };
                let now = clock_us();
                if first.is_none() {
                    println!("첫 프레임까지: {}ms", began.elapsed().as_millis());
                    first = Some(Instant::now());
                }
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut len))?;
                let line = describe(std::slice::from_raw_parts(data, len as usize), width as usize, height as usize);
                buffer.Unlock()?;
                writeln!(out, "{now} {line}").unwrap();
            }
        }
        Ok(())
    }

    /// 모의 폰의 `System.nanoTime()`과 같은 시계.
    fn clock_us() -> i128 {
        let (mut count, mut per_second) = (0, 0);
        unsafe {
            QueryPerformanceCounter(&mut count).unwrap();
            QueryPerformanceFrequency(&mut per_second).unwrap();
        }
        i128::from(count) * 1_000_000 / i128::from(per_second)
    }

    /// 시험 화면의 값. 위쪽 12칸의 밝기와 아래쪽 4칸의 Y, U, V.
    fn describe(nv12: &[u8], width: usize, height: usize) -> String {
        assert_eq!(nv12.len(), width * height * 3 / 2);
        let mean = |x: usize, y: usize, step: usize| {
            let sum: usize = (0..64).map(|i| nv12[(y + i / 8) * width + x + i % 8 * step] as usize).sum();
            sum.div_ceil(64).to_string()
        };
        let mut values: Vec<_> = (0..12).map(|i| mean(width * (2 * i + 1) / 24, height / 8, 1)).collect();
        for i in 0..4 {
            let (x, y) = (width * (2 * i + 1) / 8 / 2 * 2, height * 5 / 8);
            values.extend([mean(x, y, 1), mean(x, height + y / 2, 2), mean(x + 1, height + y / 2, 2)]);
        }
        values.join(" ")
    }

    unsafe fn open(width: u32, height: u32, fps: u32, shared: bool) -> Result<IMFSourceReader> {
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.unwrap();
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        let began = Instant::now();
        MFEnumDeviceSources(&a, &mut list, &mut count)?;
        let enumerated = began.elapsed().as_millis();
        let devices: Vec<IMFActivate> =
            (0..count as usize).filter_map(|i| std::ptr::replace(list.add(i), None)).collect();
        let name = |d: &IMFActivate| {
            let (mut text, mut len) = (PWSTR::null(), 0);
            d.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut text, &mut len).unwrap();
            text.to_string().unwrap()
        };
        println!("Media Foundation 목록: {}", devices.iter().map(name).collect::<Vec<_>>().join(", "));
        let began = Instant::now();
        let Some(device) = devices.iter().find(|d| name(d).starts_with("Clampcam")) else {
            println!("Clampcam이 없음");
            std::process::exit(1);
        };
        if shared {
            // windows 크레이트에 없음. 값은 mfidl.h에서 가져옴.
            const SHARE_MODE: windows::core::GUID = windows::core::GUID::from_u128(0x44d1a9bc_2999_4238_ae43_0730ceb2ab1b);
            device.SetUINT32(&SHARE_MODE, 1)?;
        }
        let source = device.ActivateObject::<IMFMediaSource>()?;
        println!("목록 읽기 {enumerated}ms, 열기 {}ms", began.elapsed().as_millis());
        let reader = MFCreateSourceReaderFromMediaSource(&source, None)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let (mut seen, mut wanted) = (vec![], None);
        for i in 0.. {
            let Ok(t) = reader.GetNativeMediaType(stream, i) else { break };
            let (size, rate) = (t.GetUINT64(&MF_MT_FRAME_SIZE)?, t.GetUINT64(&MF_MT_FRAME_RATE)?);
            let kind = t.GetGUID(&MF_MT_SUBTYPE)?;
            let this = ((size >> 32) as u32, size as u32, (rate >> 32) as u32 / rate as u32);
            let code = String::from_utf8_lossy(&kind.data1.to_le_bytes()).into_owned();
            seen.push(format!("{code} {}x{}@{}", this.0, this.1, this.2));
            if this == (width, height, fps) && kind == MFVideoFormat_NV12 && wanted.is_none() {
                wanted = Some(t);
            }
        }
        println!("형식: {}", seen.join(", "));
        if shared {
            // 함께 쓰는 앱은 형식을 바꿀 수 없음.
            let now = reader.GetCurrentMediaType(stream)?;
            let (size, rate) = (now.GetUINT64(&MF_MT_FRAME_SIZE)?, now.GetUINT64(&MF_MT_FRAME_RATE)?);
            println!("지금 형식: {}x{}@{}", size >> 32, size as u32, (rate >> 32) as u32 / rate as u32);
            assert_eq!(size, u64::from(width) << 32 | u64::from(height));
            return Ok(reader);
        }
        let Some(wanted) = wanted else {
            println!("NV12 {width}x{height}@{fps} 형식이 없음");
            std::process::exit(1);
        };
        reader.SetCurrentMediaType(stream, None, &wanted)?;
        Ok(reader)
    }

    /// 오래된 앱이 쓰는 카메라 목록.
    unsafe fn direct_show() -> Result<Vec<String>> {
        const DEVICE_ENUM: windows::core::GUID = windows::core::GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
        const VIDEO_INPUT: windows::core::GUID = windows::core::GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);
        let devices: ICreateDevEnum = CoCreateInstance(&DEVICE_ENUM, None, CLSCTX_INPROC_SERVER)?;
        let mut list: Option<IEnumMoniker> = None;
        devices.CreateClassEnumerator(&VIDEO_INPUT, &mut list, 0)?;
        let Some(list) = list else { return Ok(vec![]) };
        let mut names = vec![];
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() || one[0].is_none() {
                return Ok(names);
            }
            let bag: IPropertyBag = one[0].take().unwrap().BindToStorage(None, None)?;
            let mut value = VARIANT::default();
            bag.Read(w!("FriendlyName"), &mut value, None)?;
            names.push(value.to_string());
        }
    }
}
