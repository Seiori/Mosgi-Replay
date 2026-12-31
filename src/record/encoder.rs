use super::{
    Format, Packet, Shared, TICKS_PER_SECOND, Video, new_attributes, prepare_thread, wait,
};
use std::{
    mem::ManuallyDrop,
    ptr,
    sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel},
    thread::{self, JoinHandle},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{HMODULE, LUID},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_RENDER_TARGET_VIEW_DESC,
                D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
                ID3D11DeviceContext, ID3D11Multithread, ID3D11RenderTargetView, ID3D11Texture2D,
            },
            Dxgi::{
                Common::DXGI_FORMAT_R8_UNORM, CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIFactory6,
            },
        },
        Media::MediaFoundation::*,
        System::{Com::CoTaskMemFree, Variant::VARIANT},
    },
    core::{Error, GUID, Interface, PWSTR, Result},
};

const NEEDED_SPEED: f64 = 1.3;

pub struct EncoderChoice {
    activate: IMFActivate,
    adapter: IDXGIAdapter1,
    pub name: String,
    pub graphics_card: String,
    pub hardware: bool,
    pub speed: f64,
}

pub fn find_best() -> Result<Option<EncoderChoice>> {
    prepare_thread();
    let mut fastest: Option<EncoderChoice> = None;
    for mut choice in candidates()? {
        let Ok(speed) = choice.test() else { continue };
        choice.speed = speed;
        if speed >= NEEDED_SPEED {
            return Ok(Some(choice));
        }
        if fastest.as_ref().is_none_or(|best| speed > best.speed) {
            fastest = Some(choice);
        }
    }
    Ok(fastest)
}

fn candidates() -> Result<Vec<EncoderChoice>> {
    let mut found = Vec::new();
    let mut first_adapter = None;
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory1()?;
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
            index,
            DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        ) {
            index += 1;
            let details = adapter.GetDesc1()?;
            if details.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            found.extend(list(&adapter, Some(details.AdapterLuid)).unwrap_or_default());
            first_adapter.get_or_insert(adapter);
        }
        if let Some(adapter) = &first_adapter {
            found.extend(list(adapter, None)?);
        }
    }
    Ok(found)
}

unsafe fn list(adapter: &IDXGIAdapter1, only: Option<LUID>) -> Result<Vec<EncoderChoice>> {
    unsafe {
        let wanted = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };
        let attributes = new_attributes()?;
        let flags = match only {
            Some(luid) => {
                let bytes =
                    std::slice::from_raw_parts((&raw const luid).cast::<u8>(), size_of::<LUID>());
                attributes.SetBlob(&MFT_ENUM_ADAPTER_LUID, bytes)?;
                MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER
            }
            None => MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
        };
        let mut items = ptr::null_mut();
        let mut count = 0;
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags,
            None,
            Some(&wanted),
            &attributes,
            &mut items,
            &mut count,
        )?;
        let details = adapter.GetDesc1()?;
        let end = details
            .Description
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(details.Description.len());
        let graphics_card = String::from_utf16_lossy(&details.Description[..end]);
        let mut found = Vec::new();
        for index in 0..count as usize {
            let Some(activate) = items.add(index).read() else {
                continue;
            };
            let mut name = PWSTR::null();
            let mut length = 0;
            activate.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut name, &mut length)?;
            found.push(EncoderChoice {
                activate,
                adapter: adapter.clone(),
                name: name.to_string().unwrap_or_default(),
                graphics_card: graphics_card.clone(),
                hardware: only.is_some(),
                speed: 0.,
            });
            CoTaskMemFree(Some(name.0.cast()));
        }
        CoTaskMemFree(Some(items.cast()));
        Ok(found)
    }
}

pub fn encoded_type(video: Video) -> Result<IMFMediaType> {
    let kind = video_type(&MFVideoFormat_H264, video)?;
    unsafe {
        kind.SetUINT32(&MF_MT_AVG_BITRATE, video.bitrate)?;
        kind.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
    }
    Ok(kind)
}

fn video_type(subtype: &GUID, video: Video) -> Result<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        kind.SetUINT64(
            &MF_MT_FRAME_SIZE,
            u64::from(video.size.width) << 32 | u64::from(video.size.height),
        )?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, u64::from(video.rate) << 32 | 1)?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(kind)
    }
}

fn device_manager(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager> {
    unsafe {
        let mut token = 0;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.unwrap();
        manager.ResetDevice(device, token)?;
        Ok(manager)
    }
}

pub struct Encoder {
    pub frames: SyncSender<Shared<IMFSample>>,
    thread: JoinHandle<Result<()>>,
}

impl Encoder {
    pub fn finish(self) -> Result<()> {
        drop(self.frames);
        self.thread
            .join()
            .unwrap_or_else(|_| Err(Error::new(MF_E_UNEXPECTED, "the encoder thread crashed")))
    }
}

impl EncoderChoice {
    pub fn device(&self) -> Result<ID3D11Device> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                &self.adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.unwrap();
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            Ok(device)
        }
    }

    pub fn start(
        &self,
        device: &ID3D11Device,
        video: Video,
        packets: Sender<Packet>,
    ) -> Result<Encoder> {
        unsafe {
            let encoder: IMFTransform = self.activate.ActivateObject()?;
            let attributes = encoder.GetAttributes().ok();
            let asynchronous = attributes
                .as_ref()
                .is_some_and(|attributes| attributes.GetUINT32(&MF_TRANSFORM_ASYNC) == Ok(1));
            if asynchronous && let Some(attributes) = &attributes {
                attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            }
            if self.hardware {
                let manager = device_manager(device)?;
                encoder.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            }
            if let Ok(settings) = encoder.cast::<ICodecAPI>() {
                let set = |name: &GUID, value: u32| {
                    let _ = settings.SetValue(name, &VARIANT::from(value));
                };
                set(
                    &CODECAPI_AVEncCommonRateControlMode,
                    eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
                );
                set(&CODECAPI_AVEncCommonMeanBitRate, video.bitrate);
                set(&CODECAPI_AVEncCommonMaxBitRate, video.bitrate / 2 * 3);
                set(&CODECAPI_AVEncMPVGOPSize, video.rate);
                set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0);
            }
            encoder.SetOutputType(0, &encoded_type(video)?, 0)?;
            encoder.SetInputType(0, &video_type(&MFVideoFormat_NV12, video)?, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;

            let (frames, incoming) = sync_channel(3);
            let shared = Shared((encoder, self.activate.clone()));
            let thread = thread::spawn(move || {
                prepare_thread();
                let shared = shared;
                let (encoder, activate) = shared.0;
                let result = if asynchronous {
                    run_asynchronous(&encoder, &incoming, &packets)
                } else {
                    run_synchronous(&encoder, &incoming, &packets)
                };
                let _ = encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                let _ = activate.ShutdownObject();
                result
            });
            Ok(Encoder { frames, thread })
        }
    }

    fn test(&self) -> Result<f64> {
        let video = Format::TESTED.video(2560., 1440.);
        let device = self.device()?;
        let pool = FramePool::new(&device, video)?;
        let (packets, encoded) = channel();
        let encoder = self.start(&device, video, packets)?;
        let started = Instant::now();
        for index in 0..video.rate {
            let (sample, texture) = loop {
                match pool.take() {
                    Ok(frame) => break frame,
                    Err(error)
                        if error.code() == MF_E_SAMPLEALLOCATOR_EMPTY
                            && started.elapsed().as_secs() < 4 =>
                    {
                        wait(1);
                    }
                    Err(error) => return Err(error),
                }
            };
            fill(&device, &texture, index)?;
            stamp(&sample, i64::from(index), video.rate)?;
            if encoder.frames.send(Shared(sample)).is_err() {
                break;
            }
        }
        encoder.finish()?;
        let elapsed = started.elapsed().as_secs_f64();
        let count = encoded.iter().count();
        if count < video.rate as usize {
            return Err(Error::new(
                MF_E_UNEXPECTED,
                format!("only {count} of {} pictures came out", video.rate),
            ));
        }
        Ok(count as f64 / elapsed / f64::from(video.rate))
    }
}

pub fn stamp(sample: &IMFSample, index: i64, rate: u32) -> Result<()> {
    let time = |index: i64| index * TICKS_PER_SECOND / i64::from(rate);
    unsafe {
        sample.SetSampleTime(time(index))?;
        sample.SetSampleDuration(time(index + 1) - time(index))
    }
}

fn fill(device: &ID3D11Device, texture: &ID3D11Texture2D, index: u32) -> Result<()> {
    unsafe {
        let description = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: DXGI_FORMAT_R8_UNORM,
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut view: Option<ID3D11RenderTargetView> = None;
        device.CreateRenderTargetView(texture, Some(&description), Some(&mut view))?;
        let context: ID3D11DeviceContext = device.GetImmediateContext()?;
        let shade = 0.1 + (index % 50) as f32 / 60.;
        context.ClearRenderTargetView(view.as_ref().unwrap(), &[shade; 4]);
        Ok(())
    }
}

pub struct FramePool(IMFVideoSampleAllocatorEx);

impl FramePool {
    pub fn new(device: &ID3D11Device, video: Video) -> Result<Self> {
        unsafe {
            let mut raw = ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
            let pool = IMFVideoSampleAllocatorEx::from_raw(raw);
            pool.SetDirectXManager(&device_manager(device)?)?;
            let attributes = new_attributes()?;
            attributes.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
            pool.InitializeSampleAllocatorEx(
                4,
                16,
                &attributes,
                &video_type(&MFVideoFormat_NV12, video)?,
            )?;
            Ok(Self(pool))
        }
    }

    pub fn take(&self) -> Result<(IMFSample, ID3D11Texture2D)> {
        unsafe {
            let sample = self.0.AllocateSample()?;
            let buffer = sample.GetBufferByIndex(0)?;
            let flat: IMF2DBuffer = buffer.cast()?;
            buffer.SetCurrentLength(flat.GetContiguousLength()?)?;
            let mut raw = ptr::null_mut();
            buffer
                .cast::<IMFDXGIBuffer>()?
                .GetResource(&ID3D11Texture2D::IID, &mut raw)?;
            Ok((sample, ID3D11Texture2D::from_raw(raw)))
        }
    }
}

#[allow(non_upper_case_globals)]
unsafe fn run_asynchronous(
    encoder: &IMFTransform,
    frames: &Receiver<Shared<IMFSample>>,
    packets: &Sender<Packet>,
) -> Result<()> {
    unsafe {
        let events: IMFMediaEventGenerator = encoder.cast()?;
        let mut draining = false;
        loop {
            let event = events.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0))?;
            event.GetStatus()?.ok()?;
            match MF_EVENT_TYPE(event.GetType()? as i32) {
                METransformNeedInput if !draining => match frames.recv() {
                    Ok(frame) => encoder.ProcessInput(0, &frame.0, 0)?,
                    Err(_) => {
                        draining = true;
                        encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
                        encoder.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
                    }
                },
                METransformHaveOutput => {
                    take_output(encoder, packets)?;
                }
                METransformDrainComplete => return Ok(()),
                _ => {}
            }
        }
    }
}

unsafe fn run_synchronous(
    encoder: &IMFTransform,
    frames: &Receiver<Shared<IMFSample>>,
    packets: &Sender<Packet>,
) -> Result<()> {
    unsafe {
        for frame in frames {
            encoder.ProcessInput(0, &frame.0, 0)?;
            while take_output(encoder, packets)? {}
        }
        encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
        encoder.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
        while take_output(encoder, packets)? {}
        Ok(())
    }
}

unsafe fn take_output(encoder: &IMFTransform, packets: &Sender<Packet>) -> Result<bool> {
    unsafe {
        let stream = encoder.GetOutputStreamInfo(0)?;
        let provided =
            (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        let own = if stream.dwFlags & provided == 0 {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(stream.cbSize)?)?;
            Some(sample)
        } else {
            None
        };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            pSample: ManuallyDrop::new(own),
            ..Default::default()
        }];
        let mut status = 0;
        let result = encoder.ProcessOutput(0, &mut buffers, &mut status);
        let sample = ManuallyDrop::take(&mut buffers[0].pSample);
        drop(ManuallyDrop::take(&mut buffers[0].pEvents));
        match result {
            Ok(()) => {
                if let Some(sample) = sample {
                    let _ = packets.send(Packet::Video(Shared(sample)));
                }
                Ok(true)
            }
            Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(false),
            Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                encoder.SetOutputType(0, &encoder.GetOutputAvailableType(0, 0)?, 0)?;
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }
}
