//! Refresh rate of each display, which the game's frame settings show (window.aimDesktop.displays).

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DisplayInfo {
    pub hz: Option<u32>,
    pub current: bool,
    pub primary: bool,
}

#[cfg(windows)]
pub fn displays() -> Vec<DisplayInfo> {
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
        DISPLAY_DEVICE_PRIMARY_DEVICE, ENUM_CURRENT_SETTINGS,
    };
    let mut out = Vec::new();
    for index in 0.. {
        // SAFETY: both structs are plain data, zero-initialised with their size field set, as the API requires.
        let mut device: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) } == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
            continue;
        }
        let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let ok = unsafe { EnumDisplaySettingsW(device.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0;
        let primary = device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
        let hz = (ok && mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency);
        // The window opens maximized on the primary display.
        out.push(DisplayInfo { hz, current: primary, primary });
    }
    out
}

#[cfg(not(windows))]
pub fn displays() -> Vec<DisplayInfo> {
    vec![DisplayInfo { hz: None, current: true, primary: true }]
}
