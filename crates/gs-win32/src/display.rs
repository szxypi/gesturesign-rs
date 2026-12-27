//! Per-monitor DPI, resolution, virtual screen, and refresh-rate detection with lock-free TLS caching.

use std::sync::OnceLock;
use std::time::Instant;

static MONOTONIC_EPOCH: OnceLock<Instant> = OnceLock::new();

/// Returns strictly monotonic elapsed milliseconds since process start.
#[must_use]
pub fn monotonic_ms() -> i64 {
    let start = MONOTONIC_EPOCH.get_or_init(Instant::now);
    start.elapsed().as_millis() as i64
}

/// Cached geometry, DPI scale, and refresh pacing for a single active monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayMetrics {
    /// Physical DPI scale ratio (`1.0` = 96 DPI, `2.0` = 192 DPI).
    pub dpi_scale: f32,
    /// Integer DPI percentage (`100`..=`400`).
    pub dpi_scale_pct: u16,
    /// Display refresh rate in Hz (`60`, `120`, `144`, `240`, etc.).
    pub refresh_hz: u32,
    /// Frame-paced HUD redraw interval matched to `refresh_hz` (`3`..=`20` ms).
    pub hud_interval_ms: i64,
    /// True when running inside a Windows Terminal Services / RDP remote session (`SM_REMOTESESSION`).
    pub is_remote_session: bool,
    /// Monitor bounds `(left, top, right, bottom)` in physical pixels.
    pub monitor_rect: (i32, i32, i32, i32),
    /// Work area `(left, top, right, bottom)` excluding taskbar in physical pixels.
    pub work_rect: (i32, i32, i32, i32),
    /// Virtual desktop span `(left, top, right, bottom)` across all monitors.
    pub virtual_rect: (i32, i32, i32, i32),
}

impl Default for DisplayMetrics {
    fn default() -> Self {
        Self {
            dpi_scale: 1.0,
            dpi_scale_pct: 100,
            refresh_hz: 60,
            hud_interval_ms: 16,
            is_remote_session: false,
            monitor_rect: (0, 0, 1920, 1080),
            work_rect: (0, 0, 1920, 1040),
            virtual_rect: (0, 0, 1920, 1080),
        }
    }
}

/// Computes HUD redraw interval (ms) synced to native refresh rate (`3..=16 ms` local, `>= 20 ms` over RDP).
#[must_use]
pub const fn hud_interval_for_display(refresh_hz: u32, is_remote_session: bool) -> i64 {
    let base = refresh_to_hud_interval_ms(refresh_hz);
    if is_remote_session && base < 20 {
        20
    } else {
        base
    }
}

/// Computes HUD redraw interval (ms) synced to the monitor's native refresh rate (`3..=16 ms`).
#[must_use]
pub const fn refresh_to_hud_interval_ms(refresh_hz: u32) -> i64 {
    let hz = if refresh_hz < 24 {
        60
    } else if refresh_hz > 500 {
        500
    } else {
        refresh_hz
    };
    let ms = 1000_i64 / (hz as i64);
    if ms < 3 {
        3
    } else if ms > 16 {
        16
    } else {
        ms
    }
}

/// Scales a logical `96 DPI` pixel distance into physical pixels for `dpi_scale_pct` (`100..=400`).
#[must_use]
pub const fn scale_logical_px(logical_px: i32, dpi_scale_pct: u16) -> i32 {
    let pct = if dpi_scale_pct < 100 {
        100
    } else if dpi_scale_pct > 400 {
        400
    } else {
        dpi_scale_pct
    };
    ((((logical_px as i64) * (pct as i64)) + 50) / 100) as i32
}

/// Enables process-wide `PER_MONITOR_AWARE_V2` DPI handling at startup (idempotent).
pub fn ensure_process_dpi_aware() {
    #[cfg(windows)]
    win_impl::ensure_process_dpi();
}

/// Ensures the calling Win32 thread uses `PER_MONITOR_AWARE_V2` coordinates (cached per thread).
pub fn ensure_thread_per_monitor_dpi() {
    #[cfg(windows)]
    win_impl::ensure_thread_dpi();
}

/// Invalidates cached display geometry, DPI, and refresh rates across all threads.
pub fn invalidate_display_cache() {
    #[cfg(windows)]
    win_impl::invalidate_cache();
}

/// Returns cached monitor DPI, work area, virtual desktop bounds, and refresh pacing at physical `(x, y)`.
#[must_use]
pub fn monitor_metrics_at(x: i32, y: i32) -> DisplayMetrics {
    #[cfg(windows)]
    {
        win_impl::metrics_at(x, y)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        DisplayMetrics::default()
    }
}

#[cfg(windows)]
mod win_impl {
    use super::{DisplayMetrics, hud_interval_for_display, monotonic_ms};
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetProcessDpiAwarenessContext, SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_REMOTESESSION,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };
    use windows::core::PCWSTR;

    const CACHE_TTL_MS: i64 = 5000;
    const CACHE_SLOTS: usize = 8;

    static DISPLAY_EPOCH: AtomicU64 = AtomicU64::new(1);

    #[derive(Clone, Copy, Default)]
    struct CachedMonitor {
        epoch: u64,
        hmon: isize,
        checked_ms: i64,
        metrics: DisplayMetrics,
    }

    struct MonitorCache {
        slots: [CachedMonitor; CACHE_SLOTS],
        cursor: usize,
    }

    impl MonitorCache {
        const fn new() -> Self {
            Self {
                slots: [CachedMonitor {
                    epoch: 0,
                    hmon: 0,
                    checked_ms: 0,
                    metrics: DisplayMetrics {
                        dpi_scale: 1.0,
                        dpi_scale_pct: 100,
                        refresh_hz: 60,
                        hud_interval_ms: 16,
                        is_remote_session: false,
                        monitor_rect: (0, 0, 1920, 1080),
                        work_rect: (0, 0, 1920, 1040),
                        virtual_rect: (0, 0, 1920, 1080),
                    },
                }; CACHE_SLOTS],
                cursor: 0,
            }
        }
    }

    thread_local! {
        static THREAD_DPI_SET: Cell<bool> = const { Cell::new(false) };
        static TLS_MONITORS: RefCell<MonitorCache> = const { RefCell::new(MonitorCache::new()) };
    }

    pub fn ensure_process_dpi() {
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        ensure_thread_dpi();
    }

    pub fn ensure_thread_dpi() {
        THREAD_DPI_SET.with(|flag| {
            if !flag.get() {
                let _ = unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                };
                flag.set(true);
            }
        });
    }

    pub fn invalidate_cache() {
        DISPLAY_EPOCH.fetch_add(1, Ordering::AcqRel);
    }

    pub fn metrics_at(x: i32, y: i32) -> DisplayMetrics {
        ensure_thread_dpi();
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let hmon_raw = hmon.0 as isize;
        let now = monotonic_ms();
        let epoch = DISPLAY_EPOCH.load(Ordering::Acquire);

        if hmon_raw != 0 {
            let hit = TLS_MONITORS.with(|cell| {
                let cache = cell.borrow();
                cache.slots.iter().find_map(|entry| {
                    (entry.epoch == epoch
                        && entry.hmon == hmon_raw
                        && now.saturating_sub(entry.checked_ms) <= CACHE_TTL_MS)
                        .then_some(entry.metrics)
                })
            });
            if let Some(m) = hit {
                return m;
            }
        }

        let metrics = query_monitor_metrics(hmon);
        if hmon_raw != 0 {
            TLS_MONITORS.with(|cell| {
                let mut cache = cell.borrow_mut();
                if let Some(slot) = cache.slots.iter_mut().find(|s| s.hmon == hmon_raw) {
                    *slot = CachedMonitor {
                        epoch,
                        hmon: hmon_raw,
                        checked_ms: now,
                        metrics,
                    };
                } else {
                    let idx = cache.cursor % CACHE_SLOTS;
                    cache.cursor = idx + 1;
                    cache.slots[idx] = CachedMonitor {
                        epoch,
                        hmon: hmon_raw,
                        checked_ms: now,
                        metrics,
                    };
                }
            });
        }
        metrics
    }

    fn query_virtual_rect() -> (i32, i32, i32, i32) {
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(640);
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(480);
        (vx, vy, vx + vw, vy + vh)
    }

    fn query_monitor_metrics(hmon: windows::Win32::Graphics::Gdi::HMONITOR) -> DisplayMetrics {
        let virtual_rect = query_virtual_rect();
        if hmon.0.is_null() {
            return DisplayMetrics {
                virtual_rect,
                ..DisplayMetrics::default()
            };
        }

        let mut mi_ex = MONITORINFOEXW {
            monitorInfo: MONITORINFO {
                cbSize: size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            szDevice: [0_u16; 32],
        };
        let has_info = unsafe {
            GetMonitorInfoW(hmon, (&raw mut mi_ex.monitorInfo).cast::<MONITORINFO>())
        }
        .as_bool();
        if !has_info {
            return DisplayMetrics {
                virtual_rect,
                ..DisplayMetrics::default()
            };
        }

        let mr = mi_ex.monitorInfo.rcMonitor;
        let wr = mi_ex.monitorInfo.rcWork;
        let monitor_rect = (mr.left, mr.top, mr.right, mr.bottom);
        let work_rect = (wr.left, wr.top, wr.right, wr.bottom);

        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_err()
            || dpi_x == 0
        {
            dpi_x = 96;
        }
        let dpi_scale_pct = ((dpi_x * 100 + 48) / 96).clamp(100, 400) as u16;
        let dpi_scale = f32::from(dpi_scale_pct) / 100.0;

        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let mut refresh_hz: u32 = 60;
        let has_mode = unsafe {
            EnumDisplaySettingsW(
                PCWSTR(mi_ex.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
            )
        }
        .as_bool();
        if has_mode && dm.dmDisplayFrequency > 1 {
            refresh_hz = dm.dmDisplayFrequency.clamp(24, 500);
        }
        let is_remote_session = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;

        DisplayMetrics {
            dpi_scale,
            dpi_scale_pct,
            refresh_hz,
            hud_interval_ms: hud_interval_for_display(refresh_hz, is_remote_session),
            is_remote_session,
            monitor_rect,
            work_rect,
            virtual_rect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_interval_and_dpi_threshold_scaling() {
        assert_eq!(refresh_to_hud_interval_ms(60), 16);
        assert_eq!(refresh_to_hud_interval_ms(75), 13);
        assert_eq!(refresh_to_hud_interval_ms(120), 8);
        assert_eq!(refresh_to_hud_interval_ms(144), 6);
        assert_eq!(refresh_to_hud_interval_ms(165), 6);
        assert_eq!(refresh_to_hud_interval_ms(240), 4);
        assert_eq!(refresh_to_hud_interval_ms(360), 3);
        assert_eq!(hud_interval_for_display(144, false), 6);
        assert_eq!(hud_interval_for_display(144, true), 20);

        assert_eq!(scale_logical_px(8, 100), 8);
        assert_eq!(scale_logical_px(8, 150), 12);
        assert_eq!(scale_logical_px(8, 200), 16);
        assert_eq!(scale_logical_px(14, 200), 28);
    }
}
