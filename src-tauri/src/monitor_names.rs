//! The monitors' names as the system shows them ("LG Ultra HD", "Internal
//! Display"): Tauri gives only system identifiers ("Monitor #41055" on
//! macOS, its model number; `\\.\DISPLAY5` on Windows). The only code that
//! asks the system for them: AppKit on macOS, Windows' display
//! configuration on Windows. The decisions (matching them to Tauri's
//! monitors, a laptop's own panel) are in `display.rs`, with tests.

use tauri::{AppHandle, Monitor, Runtime};

/// Each monitor's name as the system shows it, in order; `None` where it
/// isn't known (then Tauri's is used). `Err` (why, with no device's name)
/// if the system couldn't be asked: for the problem log.
pub fn friendly<R: Runtime>(
    app: &AppHandle<R>,
    monitors: &[Monitor],
) -> Result<Vec<Option<String>>, String> {
    if monitors.is_empty() {
        return Ok(Vec::new());
    }
    platform::friendly(app, monitors)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;
    use tauri::{AppHandle, Monitor, Runtime};

    use crate::display::{names_by, top_down_y};

    pub fn friendly<R: Runtime>(
        app: &AppHandle<R>,
        monitors: &[Monitor],
    ) -> Result<Vec<Option<String>>, String> {
        // AppKit answers on the main thread only.
        let screens = if MainThreadMarker::new().is_some() {
            screens()
        } else {
            let (send, receive) = channel();
            app.run_on_main_thread(move || {
                let _ = send.send(screens());
            })
            .map_err(|err| format!("the main thread couldn't be asked: {err}"))?;
            receive
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| "the main thread didn't answer within 2 s".to_owned())?
        };
        // Tauri places monitors by their top-left corners, in pixels.
        let corners: Vec<(i64, i64)> = monitors
            .iter()
            .map(|monitor| {
                let at = monitor.position().to_logical::<f64>(monitor.scale_factor());
                (at.x.round() as i64, at.y.round() as i64)
            })
            .collect();
        Ok(names_by(&corners, &screens))
    }

    /// Each screen's top-left corner (in points, down from the main
    /// screen's top, as Tauri places monitors) and its name.
    fn screens() -> Vec<((i64, i64), String)> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Vec::new();
        };
        let screens = NSScreen::screens(mtm).to_vec();
        // The main screen (with the menu bar) is first: AppKit's y is
        // measured up from its bottom.
        let Some(main) = screens.first() else {
            return Vec::new();
        };
        let main_height = main.frame().size.height;
        screens
            .iter()
            .map(|screen| {
                let frame = screen.frame();
                let corner = (
                    frame.origin.x.round() as i64,
                    top_down_y(main_height, frame.origin.y, frame.size.height),
                );
                (corner, screen.localizedName().to_string())
            })
            .collect()
    }
}

#[cfg(windows)]
mod platform {
    use tauri::{AppHandle, Monitor, Runtime};
    use windows::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    use crate::display::{names_by, windows_internal, windows_name};

    pub fn friendly<R: Runtime>(
        _: &AppHandle<R>,
        monitors: &[Monitor],
    ) -> Result<Vec<Option<String>>, String> {
        let named = by_device()?;
        // Tauri's name for a monitor is its device (`\\.\DISPLAY5`).
        let devices: Vec<String> = monitors
            .iter()
            .map(|monitor| monitor.name().cloned().unwrap_or_default())
            .collect();
        Ok(names_by(&devices, &named))
    }

    /// Each active display's device and its name, as Windows shows it.
    fn by_device() -> Result<Vec<(String, String)>, String> {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        // SAFETY: two out-parameters, valid for the call.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if sized != ERROR_SUCCESS {
            return Err(format!(
                "the displays couldn't be counted (error {})",
                sized.0
            ));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: buffers of the lengths given; Windows may lower the counts.
        let queried = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if queried != ERROR_SUCCESS {
            return Err(format!(
                "the displays couldn't be listed (error {})",
                queried.0
            ));
        }
        paths.truncate(path_count as usize);
        // A display Windows can't describe keeps Tauri's name.
        Ok(paths
            .iter()
            .filter_map(|path| {
                let device = source_device(path)?;
                let (friendly, technology) = target_name(path)?;
                let name = windows_name(&friendly, windows_internal(technology))?;
                Some((device, name))
            })
            .collect())
    }

    /// The display's device (`\\.\DISPLAY5`).
    fn source_device(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: the struct is `#[repr(C)]` with its header first, and the
        // pointer covers all of it (the size the header states), which
        // Windows fills in.
        let asked = unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut source).cast()) };
        (asked == 0).then(|| text(&source.viewGdiDeviceName))
    }

    /// The monitor's own name, and how it's connected.
    fn target_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<(String, i32)> {
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: as in `source_device`.
        let asked = unsafe { DisplayConfigGetDeviceInfo(std::ptr::from_mut(&mut target).cast()) };
        (asked == 0).then(|| {
            (
                text(&target.monitorFriendlyDeviceName),
                target.outputTechnology.0,
            )
        })
    }

    /// A fixed-size UTF-16 field, up to its first NUL.
    fn text(chars: &[u16]) -> String {
        let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
        String::from_utf16_lossy(&chars[..end])
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use tauri::{AppHandle, Monitor, Runtime};

    pub fn friendly<R: Runtime>(
        _: &AppHandle<R>,
        monitors: &[Monitor],
    ) -> Result<Vec<Option<String>>, String> {
        Ok(vec![None; monitors.len()])
    }
}
