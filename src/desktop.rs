//! Desktop capture backends used by Computer use and the native browser panel.
//!
//! Linux capture and input use X11 or the desktop portals, depending on the active session.

#[cfg(not(target_os = "linux"))]
use image::RgbaImage;

#[derive(Clone, Copy, Debug)]
pub struct DisplayInfo {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// Two helpers run as this program, started by itself: the reader of screen frames, so that a fault
/// in the library it uses cannot take the window down, and the one that takes the model's X11
/// pointer away should this program end without doing so. Does not return in a helper.
#[cfg(target_os = "linux")]
pub fn help_if_asked() {
    let arguments: Vec<String> = std::env::args().collect();
    match arguments.get(1).map(String::as_str) {
        Some(crate::pipewire_capture::HELPER_FLAG) => crate::pipewire_capture::helper_main(&arguments[2..]),
        Some(crate::computer::hands::x11::HELPER_FLAG) => crate::computer::hands::x11::helper_main(&arguments[2..]),
        _ => {}
    }
}

pub fn default_display(displays: &[DisplayInfo]) -> Option<&DisplayInfo> {
    displays
        .iter()
        .find(|display| display.primary)
        .or_else(|| {
            displays
                .iter()
                .find(|display| (display.x, display.y) == (0, 0))
        })
        .or_else(|| displays.first())
}

#[cfg(not(target_os = "linux"))]
pub struct CapturedArea {
    pub image: RgbaImage,
    pub x: i32,
    pub y: i32,
}

#[cfg(target_os = "linux")]
mod platform {
    use super::DisplayInfo;
    use ashpd::desktop::{
        remote_desktop::{Axis, DeviceType, KeyState, RemoteDesktop},
        screencast::{CursorMode, SourceType},
        screenshot::Screenshot,
        PersistMode, Session,
    };
    use ashpd::{zbus, zvariant::OwnedValue};
    use image::RgbaImage;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as XprotoConnectionExt, ImageFormat, ImageOrder};
    use x11rb::rust_connection::RustConnection;

    fn ensure_x11() -> Result<(), String> {
        if std::env::var_os("DISPLAY").is_none() {
            return Err(String::from(
                "Computer use needs an X11 desktop session; DISPLAY is not set.",
            ));
        }
        Ok(())
    }

    fn connect() -> Result<(RustConnection, usize), String> {
        ensure_x11()?;
        x11rb::connect(None)
            .map_err(|problem| format!("Could not connect to the X11 display: {problem}"))
    }

    fn capture_region(
        connection: &RustConnection,
        screen_number: usize,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage, String> {
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 24_000_000 {
            return Err(String::from(
                "The display region is too large to capture safely.",
            ));
        }
        let x = i16::try_from(x)
            .map_err(|_| String::from("The display x position is out of range."))?;
        let y = i16::try_from(y)
            .map_err(|_| String::from("The display y position is out of range."))?;
        let width =
            u16::try_from(width).map_err(|_| String::from("The display width is out of range."))?;
        let height = u16::try_from(height)
            .map_err(|_| String::from("The display height is out of range."))?;
        let screen = connection
            .setup()
            .roots
            .get(screen_number)
            .ok_or_else(|| String::from("The X11 display has no screen."))?;
        let reply = connection
            .get_image(
                ImageFormat::Z_PIXMAP,
                screen.root,
                x,
                y,
                width,
                height,
                u32::MAX,
            )
            .map_err(|problem| format!("Could not request an X11 screenshot: {problem}"))?
            .reply()
            .map_err(|problem| format!("Could not capture the X11 screen: {problem}"))?;
        let format = connection
            .setup()
            .pixmap_formats
            .iter()
            .find(|format| format.depth == screen.root_depth)
            .ok_or_else(|| String::from("The X11 screen pixel format is unavailable."))?;
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|depth| depth.visuals.iter())
            .find(|visual| visual.visual_id == screen.root_visual)
            .ok_or_else(|| String::from("The X11 screen colour format is unavailable."))?;
        let bytes_per_pixel = usize::from(format.bits_per_pixel).div_ceil(8);
        let scanline_pad = usize::from(format.scanline_pad).max(8);
        let row_bytes = usize::from(width)
            .checked_mul(bytes_per_pixel)
            .ok_or_else(|| String::from("The X11 screenshot size is invalid."))?;
        let stride = row_bytes
            .checked_add(scanline_pad / 8 - 1)
            .map(|value| value / (scanline_pad / 8) * (scanline_pad / 8))
            .ok_or_else(|| String::from("The X11 screenshot row is invalid."))?;
        if reply.data.len() < stride.saturating_mul(usize::from(height)) {
            return Err(String::from("The X11 screenshot data was incomplete."));
        }
        let mut rgba = vec![0; usize::from(width) * usize::from(height) * 4];
        // How nearly every screen has it: blue, green, red and a byte for nothing.
        if bytes_per_pixel == 4 && connection.setup().image_byte_order == ImageOrder::LSB_FIRST && (visual.red_mask, visual.green_mask, visual.blue_mask) == (0xFF_0000, 0xFF00, 0xFF) {
            for (from, to) in reply.data.chunks_exact(stride).zip(rgba.chunks_exact_mut(usize::from(width) * 4)) {
                for (from, to) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
                    to.copy_from_slice(&[from[2], from[1], from[0], 255]);
                }
            }
            return RgbaImage::from_raw(u32::from(width), u32::from(height), rgba).ok_or_else(|| String::from("The X11 screenshot pixels could not be decoded."));
        }
        for row in 0..usize::from(height) {
            for column in 0..usize::from(width) {
                let start = row * stride + column * bytes_per_pixel;
                let pixel_bytes = &reply.data[start..start + bytes_per_pixel];
                let pixel = if connection.setup().image_byte_order == ImageOrder::LSB_FIRST {
                    pixel_bytes
                        .iter()
                        .enumerate()
                        .fold(0u32, |value, (index, byte)| {
                            value | (u32::from(*byte) << (index * 8))
                        })
                } else {
                    pixel_bytes
                        .iter()
                        .fold(0u32, |value, byte| (value << 8) | u32::from(*byte))
                };
                let target = (row * usize::from(width) + column) * 4;
                rgba[target] = channel(pixel, visual.red_mask);
                rgba[target + 1] = channel(pixel, visual.green_mask);
                rgba[target + 2] = channel(pixel, visual.blue_mask);
                rgba[target + 3] = 255;
            }
        }
        RgbaImage::from_raw(u32::from(width), u32::from(height), rgba)
            .ok_or_else(|| String::from("The X11 screenshot pixels could not be decoded."))
    }

    /// A part of the X11 desktop, over all its screens.
    pub fn capture_area(area: &crate::computer::geometry::Rect) -> Result<RgbaImage, String> {
        let (connection, screen_number) = connect()?;
        capture_region(
            &connection,
            screen_number,
            area.x.round() as i32,
            area.y.round() as i32,
            area.w.round().max(0.0) as u32,
            area.h.round().max(0.0) as u32,
        )
    }

    /// The shared screen that lies where the desktop has this one. The first call asks the user.
    pub fn capture_shared(screen: &crate::computer::geometry::Screen) -> Result<RgbaImage, String> {
        let shared = wayland_displays(true)?;
        let id = match &shared[..] {
            [only] => only.id,
            all => {
                all.iter()
                    .find(|d| (f64::from(d.x) - screen.area.x).abs() < 2.0 && (f64::from(d.y) - screen.area.y).abs() < 2.0)
                    .ok_or_else(|| format!("screen {} was not shared in the dialog of the desktop", screen.number))?
                    .id
            }
        };
        wayland_capture_display(id).map(|(_, image)| image)
    }

    /// The shared screen a place lies on.
    pub fn shared_screen_at(x: f64, y: f64) -> Result<u32, String> {
        let shared = wayland_displays(true)?;
        shared
            .iter()
            .find(|d| {
                x >= f64::from(d.x)
                    && y >= f64::from(d.y)
                    && x < f64::from(d.x) + f64::from(d.width)
                    && y < f64::from(d.y) + f64::from(d.height)
            })
            .map(|d| d.id)
            .ok_or_else(|| String::from("that place is on a screen that was not shared in the dialog of the desktop"))
    }

    fn channel(pixel: u32, mask: u32) -> u8 {
        if mask == 0 {
            return 0;
        }
        let shift = mask.trailing_zeros();
        let maximum = mask >> shift;
        (((pixel & mask) >> shift) * 255 / maximum) as u8
    }

    #[derive(Clone, Copy)]
    struct PortalStream {
        node: u32,
        position: Option<(i32, i32)>,
        display: DisplayInfo,
    }

    struct PortalDesktop {
        screencast: ashpd::desktop::screencast::Screencast<'static>,
        // Reads the frames of the shared screens from PipeWire; started when one is first wanted.
        grabber: Option<crate::pipewire_capture::Grabber>,
        remote: RemoteDesktop<'static>,
        clip: Option<crate::clipboard_portal::Clip>,
        session: Session<'static, RemoteDesktop<'static>>,
        streams: Vec<PortalStream>,
        pointer_granted: bool,
        keyboard_granted: bool,
        disconnected: bool,
        last_used: std::time::Instant,
    }

    static WAYLAND_PORTAL: OnceLock<Mutex<Option<PortalDesktop>>> = OnceLock::new();
    // Display IDs belong to one permission session. A new session can share different monitors.
    static NEXT_PORTAL_DISPLAY: AtomicU32 = AtomicU32::new(1);
    // What the user answered, when that was no: every further picture would ask them again.
    static REFUSED: Mutex<Option<String>> = Mutex::new(None);
    // How long the question of the desktop may stay unanswered.
    const ANSWER: Duration = Duration::from_secs(120);

    /// A new task may ask for the screens again after the user has said no.
    pub fn may_ask_again() {
        if let Ok(mut refused) = REFUSED.lock() {
            *refused = None;
        }
    }

    // Waits for the user, but not forever.
    async fn answered<T>(question: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
        let (late, until) = futures::channel::oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(ANSWER);
            let _ = late.send(());
        });
        match futures::future::select(Box::pin(question), until).await {
            futures::future::Either::Left((answer, _)) => answer,
            futures::future::Either::Right(_) => Err(format!("The desktop asked whether the screens may be shared, and nobody answered within {} seconds.", ANSWER.as_secs())),
        }
    }
    impl PortalDesktop {
        fn start() -> Result<Self, String> {
            let mut portal = futures::executor::block_on(async {
                let remote = RemoteDesktop::new().await.map_err(portal_error)?;
                let screencast = ashpd::desktop::screencast::Screencast::new()
                    .await
                    .map_err(portal_error)?;
                let session = remote.create_session().await.map_err(portal_error)?;
                remote
                    .select_devices(
                        &session,
                        DeviceType::Keyboard | DeviceType::Pointer,
                        None,
                        PersistMode::DoNot,
                    )
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                let clip = crate::clipboard_portal::Clip::ask(&session).await;
                // ScreenCast rejects persistence when selecting sources for a RemoteDesktop session.
                screencast
                    .select_sources(
                        &session,
                        CursorMode::Embedded,
                        SourceType::Monitor.into(),
                        true,
                        None,
                        PersistMode::DoNot,
                    )
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                let question = async { remote.start(&session, None).await.map_err(portal_error)?.response().map_err(portal_error) };
                let selected = match answered(question).await {
                    Ok(selected) => selected,
                    Err(problem) => {
                        // This takes the question off the screen, too.
                        let _ = session.close().await;
                        return Err(problem);
                    }
                };
                let devices = selected.devices();
                let streams = selected
                    .streams()
                    .ok_or_else(|| String::from("The screen sharing portal returned no displays."))?
                    .iter()
                    .filter_map(|stream| {
                        let position = stream.position();
                        let (x, y) = position.unwrap_or((0, 0));
                        let (width, height) = stream.size()?;
                        if width <= 0 || height <= 0 {
                            return None;
                        }
                        Some(PortalStream {
                            node: stream.pipe_wire_node_id(),
                            position,
                            display: DisplayInfo {
                                id: NEXT_PORTAL_DISPLAY.fetch_add(1, Ordering::Relaxed),
                                x,
                                y,
                                width: width as u32,
                                height: height as u32,
                                primary: false,
                            },
                        })
                    })
                    .collect::<Vec<_>>();
                if streams.is_empty() {
                    return Err(String::from(
                        "The screen sharing portal returned no usable display sizes.",
                    ));
                }
                Ok::<_, String>(Self {
                    screencast,
                    grabber: None,
                    remote,
                    clip,
                    session,
                    streams,
                    pointer_granted: devices.contains(DeviceType::Pointer),
                    keyboard_granted: devices.contains(DeviceType::Keyboard),
                    disconnected: false,
                    last_used: std::time::Instant::now(),
                })
            })?;
            mark_wayland_primary(&mut portal.streams, wayland_primary_position());
            Ok(portal)
        }

        /// The newest frame of a shared screen, read from PipeWire.
        fn grab(&mut self, display: u32) -> Result<(DisplayInfo, RgbaImage), String> {
            crate::pipewire_capture::available()?;
            let stream = self.active_stream(display)?;
            let Self { screencast, session, grabber, streams, .. } = self;
            let mut open_fd = || {
                futures::executor::block_on(screencast.open_pipe_wire_remote(&*session)).map_err(portal_error)
            };
            if grabber.is_none() {
                let nodes: Vec<u32> = streams.iter().map(|one| one.node).collect();
                let sizes: Vec<(u32, u32, u32)> =
                    streams.iter().map(|one| (one.node, one.display.width, one.display.height)).collect();
                *grabber = Some(crate::pipewire_capture::Grabber::new(nodes, sizes, &mut open_fd));
            }
            let image = grabber
                .as_mut()
                .expect("the grabber was made")
                .grab(stream.node, 3.0, &mut open_fd)?;
            Ok((stream.display, image))
        }

        fn active_stream(&self, display: u32) -> Result<PortalStream, String> {
            self.streams
                .iter()
                .find(|stream| stream.display.id == display)
                .copied()
                .ok_or_else(|| String::from("The selected display is no longer shared."))
        }
    }

    fn mark_wayland_primary(streams: &mut [PortalStream], position: Option<(i32, i32)>) {
        // Portal stream order is unrelated to the compositor's primary display.
        let Some(position) = position else { return };
        if let Some(stream) = streams
            .iter_mut()
            .find(|stream| stream.position == Some(position))
        {
            stream.display.primary = true;
        }
    }

    fn wayland_primary_position() -> Option<(i32, i32)> {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("kde") || name.eq_ignore_ascii_case("plasma"))
        {
            let output =
                crate::util::capture("kscreen-doctor", &["--json"], Duration::from_secs(2));
            return if output.ok {
                plasma_primary_position(&output.out)
            } else {
                None
            };
        }
        futures::executor::block_on(mutter_primary_position())
    }

    fn plasma_primary_position(output: &str) -> Option<(i32, i32)> {
        let config: serde_json::Value = serde_json::from_str(output).ok()?;
        let primary = config["outputs"].as_array()?.iter().find(|output| {
            output["connected"] == true
                && output["enabled"] != false
                && (output["priority"] == 1 || output["primary"] == true)
        })?;
        let pos = &primary["pos"];
        Some((
            pos["x"].as_i64()?.try_into().ok()?,
            pos["y"].as_i64()?.try_into().ok()?,
        ))
    }

    async fn mutter_primary_position() -> Option<(i32, i32)> {
        type Properties = HashMap<String, OwnedValue>;
        type MonitorSpec = (String, String, String, String);
        type Mode = (String, i32, i32, f64, f64, Vec<f64>, Properties);
        type Monitor = (MonitorSpec, Vec<Mode>, Properties);
        type LogicalMonitor = (i32, i32, f64, u32, bool, Vec<MonitorSpec>, Properties);

        let connection = zbus::connection::Builder::session()
            .ok()?
            .method_timeout(Duration::from_secs(2))
            .build()
            .await
            .ok()?;
        let display_config = zbus::Proxy::new(
            &connection,
            "org.gnome.Mutter.DisplayConfig",
            "/org/gnome/Mutter/DisplayConfig",
            "org.gnome.Mutter.DisplayConfig",
        )
        .await
        .ok()?;
        let (_, _, logical_monitors, _): (u32, Vec<Monitor>, Vec<LogicalMonitor>, Properties) =
            display_config.call("GetCurrentState", &()).await.ok()?;
        logical_monitors
            .into_iter()
            .find_map(|(x, y, _, _, primary, _, _)| primary.then_some((x, y)))
    }

    fn portal_error(problem: impl std::fmt::Display) -> String {
        format!("The Wayland desktop portal could not complete computer use: {problem}")
    }

    fn with_portal<T>(
        start_session: bool,
        action: impl FnOnce(&mut PortalDesktop) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut held = WAYLAND_PORTAL
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map_err(|_| String::from("The Wayland desktop portal is busy."))?;
        if start_session
            && held.as_ref().is_some_and(|portal| {
                portal.disconnected || portal.last_used.elapsed() > Duration::from_secs(1800)
            })
        {
            if let Some(old) = held.take() {
                let _ = futures::executor::block_on(old.session.close());
            }
        }
        if start_session && held.is_none() {
            let mut refused = REFUSED.lock().map_err(|_| String::from("The Wayland desktop portal is busy."))?;
            if let Some(problem) = refused.as_ref() {
                return Err(problem.clone());
            }
            match PortalDesktop::start() {
                Ok(portal) => *held = Some(portal),
                Err(problem) => {
                    *refused = Some(problem.clone());
                    return Err(problem);
                }
            }
        }
        let portal = held.as_mut().ok_or(
            "The Wayland desktop is no longer shared. Take a new screenshot before acting.",
        )?;
        if portal.disconnected {
            return Err(String::from(
                "The Wayland desktop is no longer shared. Take a new screenshot.",
            ));
        }
        let result = action(portal);
        portal.last_used = std::time::Instant::now();
        result
    }

    fn wayland_input<T>(
        display: u32,
        device: DeviceType,
        action: impl FnOnce(&PortalDesktop, PortalStream) -> Result<T, ashpd::Error>,
    ) -> Result<T, String> {
        with_portal(false, |portal| {
            let stream = portal.active_stream(display)?;
            let granted = match device {
                DeviceType::Pointer => portal.pointer_granted,
                DeviceType::Keyboard => portal.keyboard_granted,
                _ => false,
            };
            if !granted {
                return Err(format!(
                    "The Wayland portal did not grant {device:?} control."
                ));
            }
            let result = action(portal, stream);
            if result.is_err() {
                portal.disconnected = true;
            }
            result.map_err(portal_error)
        })
    }

    fn portal_screenshot() -> Result<RgbaImage, String> {
        let response = futures::executor::block_on(async {
            Screenshot::request()
                .interactive(false)
                .send()
                .await
                .map_err(portal_error)?
                .response()
                .map_err(portal_error)
        })?;
        let path = response.uri().to_file_path().map_err(|_| {
            String::from("The Wayland screenshot portal returned a non-file image.")
        })?;
        let bytes = std::fs::read(path)
            .map_err(|problem| format!("The Wayland screenshot could not be read: {problem}"))?;
        image::load_from_memory(&bytes)
            .map(|image| image.to_rgba8())
            .map_err(|problem| format!("The Wayland screenshot could not be decoded: {problem}"))
    }

    /// The frame of a shared screen from PipeWire alone, with no fallback: for the test that
    /// must know the stream itself was read.
    #[cfg(test)]
    pub fn wayland_pipewire_only(id: u32) -> Result<(DisplayInfo, RgbaImage), String> {
        with_portal(false, |portal| portal.grab(id))
    }

    pub fn wayland_displays(start_session: bool) -> Result<Vec<DisplayInfo>, String> {
        with_portal(start_session, |portal| {
            Ok(portal.streams.iter().map(|stream| stream.display).collect())
        })
    }

    fn wayland_capture_display(id: u32) -> Result<(DisplayInfo, RgbaImage), String> {
        // The frames of the shared screen itself, as the screen shows them now.
        match with_portal(false, |portal| portal.grab(id)) {
            Ok(frame) => return Ok(frame),
            Err(why) => {
                // Where PipeWire cannot be read, the screenshot portal still gives the screen.
                if std::env::var_os("AUTUMN_PIPEWIRE_DEBUG").is_some() {
                    eprintln!("PipeWire capture failed: {why}");
                }
            }
        }
        let (display, streams) = with_portal(false, |portal| {
            Ok((portal.active_stream(id)?.display, portal.streams.clone()))
        })?;
        let image = portal_screenshot()?;
        Ok((display, crop_wayland_screenshot(image, display, &streams)?))
    }

    fn crop_wayland_screenshot(
        image: RgbaImage,
        display: DisplayInfo,
        streams: &[PortalStream],
    ) -> Result<RgbaImage, String> {
        if streams.len() == 1 {
            if same_screen_scale(&image, display.width, display.height) {
                return Ok(image);
            }
            return Err(String::from(
                "The screenshot does not match the shared Wayland display. Share all monitors, then take a new screenshot.",
            ));
        }
        if streams.iter().any(|stream| stream.position.is_none()) {
            return Err(String::from(
                "The Wayland portal did not report the shared displays' positions.",
            ));
        }
        let min_x = streams
            .iter()
            .map(|stream| stream.display.x)
            .min()
            .unwrap_or(0);
        let min_y = streams
            .iter()
            .map(|stream| stream.display.y)
            .min()
            .unwrap_or(0);
        let max_x = streams
            .iter()
            .map(|stream| stream.display)
            .map(|stream| stream.x.saturating_add(stream.width as i32))
            .max()
            .unwrap_or(display.width as i32);
        let max_y = streams
            .iter()
            .map(|stream| stream.display)
            .map(|stream| stream.y.saturating_add(stream.height as i32))
            .max()
            .unwrap_or(display.height as i32);
        let logical_width = max_x.saturating_sub(min_x).max(1) as f64;
        let logical_height = max_y.saturating_sub(min_y).max(1) as f64;
        let scale_x = f64::from(image.width()) / logical_width;
        let scale_y = f64::from(image.height()) / logical_height;
        // A workspace screenshot uses a common scale. A single monitor image cannot be
        // safely mapped to several displays just because their resolutions match.
        if !same_screen_scale(&image, logical_width as u32, logical_height as u32) {
            return Err(String::from(
                "The Wayland screenshot did not match the shared display layout.",
            ));
        }
        let left = ((display.x - min_x) as f64 * scale_x).round().max(0.0) as u32;
        let top = ((display.y - min_y) as f64 * scale_y).round().max(0.0) as u32;
        let width = (f64::from(display.width) * scale_x).round().max(1.0) as u32;
        let height = (f64::from(display.height) * scale_y).round().max(1.0) as u32;
        if left.saturating_add(width) > image.width() || top.saturating_add(height) > image.height()
        {
            return Err(String::from("The Wayland screenshot size did not match the selected display. Take a fresh screenshot."));
        }
        Ok(image::imageops::crop_imm(&image, left, top, width, height).to_image())
    }

    fn same_screen_scale(image: &RgbaImage, width: u32, height: u32) -> bool {
        let width = f64::from(width);
        let height = f64::from(height);
        (f64::from(image.width()) / width - f64::from(image.height()) / height).abs()
            <= width.recip() + height.recip()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use image::Rgba;

        #[test]
        fn wayland_capture_uses_the_configured_primary_instead_of_the_first_stream() {
            let display = |id, x| PortalStream {
                node: id,
                position: Some((x, 0)),
                display: DisplayInfo {
                    id,
                    x,
                    y: 0,
                    width: 8,
                    height: 4,
                    primary: false,
                },
            };
            let mut streams = [display(1, -8), display(2, 0)];
            mark_wayland_primary(&mut streams, None);
            assert!(streams.iter().all(|stream| !stream.display.primary));

            // The configured primary can have a nonzero origin. The portal can return it last.
            streams = [display(1, 0), display(2, 8)];
            mark_wayland_primary(&mut streams, Some((8, 0)));
            let displays = streams.map(|stream| stream.display);
            let primary = *super::super::default_display(&displays).unwrap();
            assert_eq!(primary.id, 2);

            let workspace = RgbaImage::from_fn(16, 4, |x, _| Rgba([u8::from(x >= 8), 0, 0, 255]));
            let image = crop_wayland_screenshot(workspace, primary, &streams).unwrap();
            assert_eq!(image.dimensions(), (8, 4));
            assert!(image.pixels().all(|pixel| *pixel == Rgba([1, 0, 0, 255])));
            assert!(crop_wayland_screenshot(RgbaImage::new(8, 4), primary, &streams).is_err());
        }

        #[test]
        fn plasma_primary_comes_from_the_enabled_output_with_priority_one() {
            let config = r#"{"outputs":[
                {"connected":true,"enabled":false,"priority":1,"pos":{"x":0,"y":0}},
                {"connected":true,"enabled":true,"priority":2,"pos":{"x":0,"y":0}},
                {"connected":true,"enabled":true,"priority":1,"pos":{"x":1920,"y":-180}}
            ]}"#;
            assert_eq!(plasma_primary_position(config), Some((1920, -180)));
        }
    }

    pub fn wayland_key(display: u32, keysym: u32, pressed: bool) -> Result<(), String> {
        wayland_input(display, DeviceType::Keyboard, |portal, _| {
            futures::executor::block_on(portal.remote.notify_keyboard_keysym(
                &portal.session,
                keysym as i32,
                if pressed {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                },
            ))
        })
    }

    /// A key by its number in the kernel's list: the same key whatever layout is in use.
    pub fn wayland_code(display: u32, code: u32, pressed: bool) -> Result<(), String> {
        wayland_input(display, DeviceType::Keyboard, |portal, _| {
            let state = if pressed { KeyState::Pressed } else { KeyState::Released };
            futures::executor::block_on(portal.remote.notify_keyboard_keycode(&portal.session, code as i32, state))
        })
    }

    pub fn wayland_lends_clipboard() -> bool {
        with_portal(false, |portal| Ok(portal.clip.as_ref().is_some_and(crate::clipboard_portal::Clip::lent))).unwrap_or(false)
    }

    /// Put a text into the clipboard, `press` the keys that paste it, and put back what was there.
    /// False: this desktop does not lend its clipboard, and nothing was done.
    pub fn wayland_paste(text: &str, press: impl FnOnce() -> Result<(), String>) -> Result<bool, String> {
        let put = with_portal(false, |portal| Ok(portal.clip.as_ref().and_then(|clip| clip.put(&portal.session, text).ok())))?;
        let Some(before) = put else { return Ok(false) };
        // The program in front is told that there is something new.
        std::thread::sleep(Duration::from_millis(80));
        let pressed = press();
        let taken = with_portal(false, |portal| portal.clip.as_ref().map_or(Ok(false), |clip| clip.taken(&portal.session, before).map_err(portal_error)))?;
        pressed?;
        if taken { Ok(true) } else { Err(String::from("The program took nothing from the clipboard.")) }
    }

    pub fn wayland_pointer(display: u32, x: i32, y: i32) -> Result<(), String> {
        wayland_input(display, DeviceType::Pointer, |portal, stream| {
            futures::executor::block_on(portal.remote.notify_pointer_motion_absolute(
                &portal.session,
                stream.node,
                f64::from(x) - f64::from(stream.display.x),
                f64::from(y) - f64::from(stream.display.y),
            ))
        })
    }

    pub fn wayland_button(display: u32, button: i32, pressed: bool) -> Result<(), String> {
        wayland_input(display, DeviceType::Pointer, |portal, _| {
            futures::executor::block_on(portal.remote.notify_pointer_button(
                &portal.session,
                button,
                if pressed {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                },
            ))
        })
    }

    pub fn wayland_scroll(display: u32, vertical: bool, step: i32) -> Result<(), String> {
        wayland_input(display, DeviceType::Pointer, |portal, _| {
            futures::executor::block_on(portal.remote.notify_pointer_axis_discrete(
                &portal.session,
                if vertical {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                step,
            ))
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::CapturedArea;

    /// `x` and `y` are real pixels, as the window itself counts them.
    #[cfg(windows)]
    pub fn capture_application_window(pid: u32, title: &str) -> Result<CapturedArea, String> {
        use crate::computer::{desk::windows as desk, picture::windows as picture};
        let window = desk::windows().into_iter().find(|w| w.pid == pid && w.title == title && !w.minimized);
        let at = window.as_ref().and_then(desk::handle).ok_or("The application window is not on the screen.")?;
        let (image, x, y) = picture::window(at)?;
        Ok(CapturedArea { image, x, y })
    }

    /// `x` and `y` are real pixels, as the window itself counts them.
    #[cfg(target_os = "macos")]
    pub fn capture_application_window(pid: u32, title: &str) -> Result<CapturedArea, String> {
        use crate::computer::{desk::macos as desk, geometry::screen_of, picture::macos as picture};
        let window = desk::windows().into_iter().find(|w| w.pid == pid && w.title == title && !w.minimized).ok_or("The application window is not on the screen.")?;
        let scale = screen_of(&desk::screens()?, &window.frame).map_or(1.0, |s| s.scale);
        let real = window.frame.scale(scale);
        let id = window.key.parse().map_err(|_| "The application window has no number.")?;
        let image = picture::window(id, real.w.round() as usize, real.h.round() as usize)?;
        Ok(CapturedArea { image, x: real.x.round() as i32, y: real.y.round() as i32 })
    }
}

#[cfg(not(target_os = "linux"))]
pub fn capture_application_window(pid: u32, title: &str) -> Result<CapturedArea, String> {
    platform::capture_application_window(pid, title)
}

#[cfg(target_os = "linux")]
pub use platform::{capture_area, capture_shared, shared_screen_at};

#[cfg(target_os = "linux")]
pub use platform::{
    may_ask_again, wayland_button, wayland_code, wayland_displays, wayland_key, wayland_lends_clipboard, wayland_paste, wayland_pointer, wayland_scroll,
};

#[cfg(all(target_os = "linux", test))]
pub use platform::wayland_pipewire_only;
