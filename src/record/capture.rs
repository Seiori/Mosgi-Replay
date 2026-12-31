use super::{
    Format, Progress, Shared, Size, TICKS_PER_SECOND, Target, Video,
    encoder::{EncoderChoice, FramePool, stamp},
    now,
};
use std::{
    mem::ManuallyDrop,
    sync::{
        atomic::Ordering,
        mpsc::{SyncSender, TrySendError},
    },
};
use windows::{
    Foundation::TimeSpan,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{CloseHandle, HANDLE, POINT, RECT},
        Graphics::{
            Direct3D11::*,
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{
                Common::{
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_RATIONAL,
                },
                IDXGIDevice,
            },
            Gdi::ClientToScreen,
        },
        Media::MediaFoundation::{IMFSample, MF_E_SAMPLEALLOCATOR_EMPTY},
        System::{
            Threading::{
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE,
                SetWaitableTimer, TIMER_ALL_ACCESS, WaitForSingleObject,
            },
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        UI::WindowsAndMessaging::{GetClientRect, IsWindow},
    },
    core::{Interface, Result, factory},
};

const CAPTURE_BUFFERS: i32 = 3;
const LONGEST_GAP: i64 = 60;

pub struct Capture {
    target: Target,
    device: ID3D11Device,
    winrt_device: IDirect3DDevice,
    captured: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    converter: Converter,
    pool: FramePool,
    video: Video,
}

impl Capture {
    pub fn new(target: Target, choice: &EncoderChoice, format: Format) -> Result<Self> {
        let device = choice.device()?;
        let item: GraphicsCaptureItem = unsafe {
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                .CreateForWindow(target.handle())?
        };
        let winrt_device: IDirect3DDevice = unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?
        };
        let captured = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            CAPTURE_BUFFERS,
            item.Size()?,
        )?;
        let session = captured.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan {
            duration: TICKS_PER_SECOND / i64::from(4 * format.rate),
        });
        let area = picture_area(target, item.Size()?);
        let video = format.video(
            f64::from(area.right - area.left),
            f64::from(area.bottom - area.top),
        );
        let converter = Converter::new(&device, video)?;
        let pool = FramePool::new(&device, video)?;
        Ok(Self {
            target,
            device,
            winrt_device,
            captured,
            session,
            converter,
            pool,
            video,
        })
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    pub fn video(&self) -> Video {
        self.video
    }

    pub fn run(
        &self,
        started: i64,
        progress: &Progress,
        frames: &SyncSender<Shared<IMFSample>>,
    ) -> Result<()> {
        let rate = i64::from(self.video.rate);
        self.session.StartCapture()?;
        let timer = Timer::new()?;
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        let mut captured_size = SizeInt32::default();
        let mut index = 0;
        while !progress.stop.load(Ordering::Relaxed)
            && unsafe { IsWindow(Some(self.target.handle())) }.as_bool()
        {
            let due = started + index * TICKS_PER_SECOND / rate;
            timer.wait_until(due)?;
            while let Ok(frame) = self.captured.TryGetNextFrame() {
                let size = frame.ContentSize()?;
                if captured_size != SizeInt32::default() && size != captured_size {
                    newest = None;
                    drop(frame);
                    self.captured.Recreate(
                        &self.winrt_device,
                        DirectXPixelFormat::B8G8R8A8UIntNormalized,
                        CAPTURE_BUFFERS,
                        size,
                    )?;
                    captured_size = size;
                    break;
                }
                captured_size = size;
                newest = Some(frame);
            }
            if let Some(frame) = &newest {
                match self.pool.take() {
                    Ok((sample, texture)) => {
                        let area = picture_area(self.target, frame.ContentSize()?);
                        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                        let picture: ID3D11Texture2D = unsafe { access.GetInterface()? };
                        self.converter.convert(&picture, area, &texture)?;
                        stamp(&sample, index, self.video.rate)?;
                        match frames.try_send(Shared(sample)) {
                            Ok(()) => {}
                            Err(TrySendError::Full(_)) => {
                                progress.missed.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(TrySendError::Disconnected(_)) => break,
                        }
                    }
                    Err(error) if error.code() == MF_E_SAMPLEALLOCATOR_EMPTY => {
                        progress.missed.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(error) => return Err(error),
                }
            }
            index += 1;
            let behind = (now() - started) * rate / TICKS_PER_SECOND - index;
            if behind > LONGEST_GAP * rate {
                break;
            }
            if behind > 2 {
                progress.missed.fetch_add(behind as u64, Ordering::Relaxed);
                index += behind;
            }
            progress.sent.store(index as u64, Ordering::Relaxed);
        }
        Ok(())
    }

    pub fn close(self) {
        let _ = self.session.Close();
        let _ = self.captured.Close();
    }
}

fn picture_area(target: Target, captured: SizeInt32) -> RECT {
    let whole = RECT {
        left: 0,
        top: 0,
        right: captured.Width.max(2),
        bottom: captured.Height.max(2),
    };
    unsafe {
        let window = target.handle();
        let mut frame = RECT::default();
        let mut client = RECT::default();
        let mut corner = POINT::default();
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
            || GetClientRect(window, &mut client).is_err()
            || !ClientToScreen(window, &mut corner).as_bool()
        {
            return whole;
        }
        let left = (corner.x - frame.left).max(0);
        let top = (corner.y - frame.top).max(0);
        let area = RECT {
            left,
            top,
            right: (left + client.right).min(whole.right),
            bottom: (top + client.bottom).min(whole.bottom),
        };
        if area.right - area.left < 2 || area.bottom - area.top < 2 {
            whole
        } else {
            area
        }
    }
}

struct Converter {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    parts: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    size: Size,
}

impl Converter {
    fn new(device: &ID3D11Device, video: Video) -> Result<Self> {
        unsafe {
            let context: ID3D11VideoContext1 = device.GetImmediateContext()?.cast()?;
            let device: ID3D11VideoDevice = device.cast()?;
            let size = video.size;
            let rate = DXGI_RATIONAL {
                Numerator: video.rate,
                Denominator: 1,
            };
            let parts =
                device.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: rate,
                    InputWidth: size.width,
                    InputHeight: size.height,
                    OutputFrameRate: rate,
                    OutputWidth: size.width,
                    OutputHeight: size.height,
                    Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
                })?;
            let processor = device.CreateVideoProcessor(&parts, 0)?;
            context.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            Ok(Self {
                device,
                context,
                parts,
                processor,
                size,
            })
        }
    }

    fn convert(&self, from: &ID3D11Texture2D, area: RECT, to: &ID3D11Texture2D) -> Result<()> {
        unsafe {
            let mut input = None;
            self.device.CreateVideoProcessorInputView(
                from,
                &self.parts,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut input),
            )?;
            let mut output = None;
            self.device.CreateVideoProcessorOutputView(
                to,
                &self.parts,
                &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut output),
            )?;
            let place = self.place(area);
            self.context
                .VideoProcessorSetStreamSourceRect(&self.processor, 0, true, Some(&area));
            self.context
                .VideoProcessorSetStreamDestRect(&self.processor, 0, true, Some(&place));
            let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(input),
                ..Default::default()
            }];
            let result = self.context.VideoProcessorBlt(
                &self.processor,
                output.as_ref().unwrap(),
                0,
                &streams,
            );
            ManuallyDrop::drop(&mut streams[0].pInputSurface);
            result
        }
    }

    fn place(&self, area: RECT) -> RECT {
        let (width, height) = (f64::from(self.size.width), f64::from(self.size.height));
        let from_width = f64::from(area.right - area.left);
        let from_height = f64::from(area.bottom - area.top);
        let scale = (width / from_width).min(height / from_height);
        let left = ((width - from_width * scale) / 2.).round() as i32;
        let top = ((height - from_height * scale) / 2.).round() as i32;
        RECT {
            left,
            top,
            right: self.size.width as i32 - left,
            bottom: self.size.height as i32 - top,
        }
    }
}

struct Timer(HANDLE);

impl Timer {
    fn new() -> Result<Self> {
        unsafe {
            Ok(Self(CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?))
        }
    }

    fn wait_until(&self, due: i64) -> Result<()> {
        let left = due - now();
        if left > 0 {
            unsafe {
                SetWaitableTimer(self.0, &-left, 0, None, None, false)?;
                WaitForSingleObject(self.0, INFINITE);
            }
        }
        Ok(())
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
