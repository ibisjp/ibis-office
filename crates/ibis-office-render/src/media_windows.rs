// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Windows' native MediaPlayer. Audio uses its playback clock; video is
//! copied from the frame-server surface into the application's image layer.
use std::{
    cell::{Cell, RefCell},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Graphics::DirectX::Direct3D11::IDirect3DSurface,
    Media::{
        Core::MediaSource,
        Playback::MediaPlayer,
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGISurface,
            },
        },
        System::WinRT::{
            Direct3D11::CreateDirect3D11SurfaceFromDXGISurface, RO_INIT_MULTITHREADED,
            RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{HSTRING, Interface, Result},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red, alpha for each pixel: the order GPUI draws images in.
    pub(crate) bgra: Arc<Vec<u8>>,
}
pub struct Player {
    player: MediaPlayer,
    ended: Arc<AtomicBool>,
    /// `play` was asked for last, not `pause`.
    wanted: AtomicBool,
    failed: Arc<AtomicBool>,
    available: Arc<AtomicBool>,
    ended_token: i64,
    failed_token: i64,
    frame_token: Option<i64>,
    video: bool,
    output: RefCell<Option<Output>>,
    /// The playback position (100 ns) of the last frame copied (`frame`).
    copied_at: Cell<Option<i64>>,
    _apartment: Apartment,
}
struct Apartment;
impl Apartment {
    fn new() -> Result<Self> {
        unsafe {
            if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                RoInitialize(RO_INIT_SINGLETHREADED)?;
            }
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}
struct Output {
    width: u32,
    height: u32,
    _device: ID3D11Device,
    context: ID3D11DeviceContext,
    texture: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    surface: IDirect3DSurface,
}
impl Output {
    fn new(width: u32, height: u32) -> Result<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            let create = |kind, device: &mut Option<_>, context: &mut Option<_>| {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(device),
                    None,
                    Some(context),
                )
            };
            create(D3D_DRIVER_TYPE_HARDWARE, &mut device, &mut context)
                .or_else(|_| create(D3D_DRIVER_TYPE_WARP, &mut device, &mut context))?;
            let device = device.unwrap();
            let context = context.unwrap();
            let mut desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut texture = None;
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.unwrap();
            let surface: IDirect3DSurface =
                CreateDirect3D11SurfaceFromDXGISurface(&texture.cast::<IDXGISurface>()?)?.cast()?;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            Ok(Self {
                width,
                height,
                _device: device,
                context,
                texture,
                staging: staging.unwrap(),
                surface,
            })
        }
    }
    fn copy(&self, player: &MediaPlayer) -> Result<Frame> {
        unsafe {
            player.CopyFrameToVideoSurface(&self.surface)?;
            self.context.CopyResource(&self.staging, &self.texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let len = (mapped.RowPitch as usize) * (self.height as usize).saturating_sub(1) + self.width as usize * 4;
            let bgra = super::opaque_bgra_rows(
                std::slice::from_raw_parts(mapped.pData as *const u8, len),
                self.width as usize,
                self.height as usize,
                mapped.RowPitch as usize,
            );
            self.context.Unmap(&self.staging, 0);
            Ok(Frame {
                width: self.width,
                height: self.height,
                bgra: Arc::new(bgra),
            })
        }
    }
}
/// A MediaPlayer made in the multithreaded apartment, whose events (a frame came, the end, a failure) come on the system's own threads. Made on the window's thread, an
/// apartment of one thread, they came through its message queue, which takes them only while there is input to the window: the picture stood still and the clip did not
/// end unless the mouse was pressed or moved (GitHub issue #497). The apartment is kept for the process (`CoIncrementMTAUsage`), so the player outlives the thread it is made on.
fn multithreaded_player() -> Result<MediaPlayer> {
    static KEPT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    KEPT.get_or_init(|| unsafe { windows::Win32::System::Com::CoIncrementMTAUsage().is_ok() });
    std::thread::spawn(|| unsafe {
        let initialized = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
        let player = MediaPlayer::new();
        if initialized {
            RoUninitialize();
        }
        player
    })
    .join()
    .unwrap_or_else(|_| Err(windows::core::Error::from_win32()))
}

fn file_uri(path: &Path) -> Option<String> {
    let canonical = path.canonicalize().ok()?;
    let raw = canonical.to_string_lossy().replace('\\', "/");
    let raw = raw
        .strip_prefix("//?/UNC/")
        .map(|p| format!("//{p}"))
        .unwrap_or_else(|| raw.strip_prefix("//?/").unwrap_or(&raw).to_owned());
    let mut encoded = String::new();
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            encoded.push(b as char);
        } else {
            use std::fmt::Write;
            write!(&mut encoded, "%{b:02X}").ok()?;
        }
    }
    Some(if encoded.starts_with("//") {
        format!("file:{encoded}")
    } else {
        format!("file:///{encoded}")
    })
}
impl Player {
    pub fn open(path: &Path, video: bool) -> Option<Self> {
        Self::open_native(path, video)
            .inspect_err(|e| log::warn!("Cannot initialize native media playback: {e}"))
            .ok()
    }
    fn open_native(path: &Path, video: bool) -> Result<Self> {
        let apartment = Apartment::new()?;
        let player = multithreaded_player()?;
        player.SetAutoPlay(false)?;
        let ended = Arc::new(AtomicBool::new(false));
        let event_ended = ended.clone();
        let ended_token = player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            event_ended.store(true, Ordering::Release);
            Ok(())
        }))?;
        let failed = Arc::new(AtomicBool::new(false));
        let event_failed = failed.clone();
        let failed_token = player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            event_failed.store(true, Ordering::Release);
            Ok(())
        }))?;
        let available = Arc::new(AtomicBool::new(false));
        let frame_token = if video {
            let ready = available.clone();
            player.SetIsVideoFrameServerEnabled(true)?;
            Some(
                player.VideoFrameAvailable(&TypedEventHandler::new(move |_, _| {
                    ready.store(true, Ordering::Release);
                    Ok(())
                }))?,
            )
        } else {
            None
        };
        let uri = file_uri(path).ok_or_else(windows::core::Error::from_win32)?;
        player.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(
            &HSTRING::from(uri),
        )?)?)?;
        Ok(Self {
            player,
            ended,
            wanted: AtomicBool::new(false),
            failed,
            available,
            ended_token,
            failed_token,
            frame_token,
            video,
            output: RefCell::new(None),
            copied_at: Cell::new(None),
            _apartment: apartment,
        })
    }
    pub fn play(&self) {
        self.ended.store(false, Ordering::Release);
        self.wanted.store(self.player.Play().is_ok(), Ordering::Release);
    }
    pub fn pause(&self) {
        self.wanted.store(false, Ordering::Release);
        self.player.Pause().ok();
    }
    pub fn rewind(&self) {
        self.seek_to_ms(0);
    }
    pub fn seek_to_ms(&self, ms: u32) {
        self.ended.store(false, Ordering::Release);
        if let Ok(s) = self.player.PlaybackSession() {
            s.SetPosition(TimeSpan {
                Duration: i64::from(ms) * 10_000,
            })
            .ok();
        }
    }
    pub fn current_time_ms(&self) -> u32 {
        self.player
            .PlaybackSession()
            .and_then(|s| s.Position())
            .map_or(0, |t| {
                (t.Duration.max(0) / 10_000).min(u32::MAX as i64) as u32
            })
    }
    /// Whole length in milliseconds (0 until the system knows it).
    pub fn duration_ms(&self) -> u32 {
        self.player
            .PlaybackSession()
            .and_then(|s| s.NaturalDuration())
            .map_or(0, |t| {
                (t.Duration.max(0) / 10_000).min(u32::MAX as i64) as u32
            })
    }
    pub fn set_volume(&self, volume: f32) {
        self.player.SetVolume(f64::from(volume.clamp(0., 1.))).ok();
    }
    /// Whether it was told to play and has neither been paused, ended nor failed. The session's own state is `Opening` (then `Buffering`) for a moment after `play`: a click or Space in that
    /// moment has to pause it, as with macOS's rate and the browser's `paused`, which change at once.
    pub fn is_playing(&self) -> bool {
        self.wanted.load(Ordering::Acquire) && !self.finished() && !self.failed.load(Ordering::Acquire)
    }
    /// Ended by the player's event, or by the position at the end where it was playing: the events of a player made on the window's thread (a single-threaded
    /// apartment) come through its message queue, which takes them only while there is input to the window, so the end (and each frame, `frame`) is not left to them
    /// (GitHub issue #497: the picture stood still and the clip never ended unless the mouse moved).
    pub fn finished(&self) -> bool {
        if self.ended.load(Ordering::Acquire) {
            return true;
        }
        if !self.wanted.load(Ordering::Acquire) {
            return false;
        }
        let (at, length) = (self.position_100ns(), self.player.PlaybackSession().and_then(|s| s.NaturalDuration()).map_or(0, |t| t.Duration));
        let at_end = length > 0 && at.is_some_and(|at| at >= length);
        if at_end {
            self.ended.store(true, Ordering::Release);
        }
        at_end
    }
    fn position_100ns(&self) -> Option<i64> {
        self.player.PlaybackSession().and_then(|s| s.Position()).ok().map(|t| t.Duration)
    }
    pub fn finished_with_trim(&self, end: u32) -> bool {
        self.finished() || (end > 0 && self.current_time_ms() >= end)
    }
    pub fn frame(&self) -> Option<Frame> {
        if !self.video {
            return None;
        }
        // A new frame: the player said so, or the position moved since the frame copied last (`finished` says why the event is not waited for).
        let at = self.position_100ns();
        let announced = self.available.swap(false, Ordering::AcqRel);
        if !announced && (at.is_none() || at == self.copied_at.get()) {
            return None;
        }
        self.copied_at.set(at);
        let session = self.player.PlaybackSession().ok()?;
        let (w, h) = (
            session.NaturalVideoWidth().ok()?,
            session.NaturalVideoHeight().ok()?,
        );
        if w == 0 || h == 0 {
            return None;
        }
        let mut output = self.output.borrow_mut();
        if output
            .as_ref()
            .is_none_or(|o| o.width != w || o.height != h)
        {
            *output = Output::new(w, h).ok();
        }
        output.as_ref()?.copy(&self.player).ok()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.player.RemoveMediaEnded(self.ended_token).ok();
        self.player.RemoveMediaFailed(self.failed_token).ok();
        if let Some(t) = self.frame_token {
            self.player.RemoveVideoFrameAvailable(t).ok();
        }
        self.player.Close().ok();
    }
}
pub fn video_aspect(path: &Path) -> Option<f64> {
    let player = Player::open(path, true)?;
    let session = player.player.PlaybackSession().ok()?;
    let (w, h) = (
        session.NaturalVideoWidth().ok()?,
        session.NaturalVideoHeight().ok()?,
    );
    (w > 0 && h > 0).then_some(w as f64 / h as f64)
}
