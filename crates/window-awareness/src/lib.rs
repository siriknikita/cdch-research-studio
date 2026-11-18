//! # window-awareness (optional, nonessential)
//!
//! Detects whether *other* top-level windows (for example a video-conferencing
//! toolbar) overlap an edge of the Studio window, so the Studio can move **its own**
//! navigation to the less obstructed side. It never reads window titles or contents,
//! never injects code, and never moves, resizes or otherwise changes other windows.
//!
//! The geometry ([`Rect`], [`edge_obstruction`], [`recommend_side`]) is pure and tested
//! on every platform. Window enumeration exists only on Windows ([`system_provider`]);
//! elsewhere it returns `None`. The Studio works identically without it.
//!
//! ## Limitations (see `docs/PLATFORM_SUPPORT.md`)
//! * Floating meeting controls are not guaranteed to be separate top-level windows,
//!   and some are drawn inside a full-screen window; such controls are invisible here.
//! * Results are geometric only: a transparent or click-through window counts as an
//!   obstruction (false positive); content drawn by the compositor without a window
//!   is missed (false negative).
//! * Coordinates are physical pixels of the virtual screen. The process must be
//!   per-monitor DPI aware (Slint's Windows backend is) for bounds to be unscaled.

#![cfg_attr(not(windows), forbid(unsafe_code))]

/// An axis-aligned rectangle in physical screen pixels, `[left, right) × [top, bottom)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Left edge (inclusive).
    pub left: i32,
    /// Top edge (inclusive).
    pub top: i32,
    /// Right edge (exclusive).
    pub right: i32,
    /// Bottom edge (exclusive).
    pub bottom: i32,
}

impl Rect {
    /// Construct from edges.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    /// Width (0 if inverted).
    pub fn width(&self) -> i64 {
        (self.right as i64 - self.left as i64).max(0)
    }
    /// Height (0 if inverted).
    pub fn height(&self) -> i64 {
        (self.bottom as i64 - self.top as i64).max(0)
    }
    /// Area in square pixels.
    pub fn area(&self) -> i64 {
        self.width() * self.height()
    }
    /// True when the rectangle has no area.
    pub fn is_empty(&self) -> bool {
        self.area() == 0
    }
    /// Intersection, or `None` when the rectangles do not overlap.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let r = Rect::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        (!r.is_empty()).then_some(r)
    }
}

/// An edge of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// Top edge.
    Top,
    /// Bottom edge.
    Bottom,
    /// Left edge.
    Left,
    /// Right edge.
    Right,
}

/// The band of `own` within `depth` pixels of `edge`.
pub fn edge_band(own: &Rect, edge: Edge, depth: i32) -> Rect {
    let d = depth.max(0);
    match edge {
        Edge::Top => Rect::new(
            own.left,
            own.top,
            own.right,
            own.top.saturating_add(d).min(own.bottom),
        ),
        Edge::Bottom => Rect::new(
            own.left,
            own.bottom.saturating_sub(d).max(own.top),
            own.right,
            own.bottom,
        ),
        Edge::Left => Rect::new(
            own.left,
            own.top,
            own.left.saturating_add(d).min(own.right),
            own.bottom,
        ),
        Edge::Right => Rect::new(
            own.right.saturating_sub(d).max(own.left),
            own.top,
            own.right,
            own.bottom,
        ),
    }
}

/// Fraction (0..=1) of the edge band covered by the union of `obstructions`.
///
/// The union is computed exactly on the grid induced by the rectangle edges, so
/// overlapping obstructions are not double-counted.
pub fn edge_obstruction(own: &Rect, edge: Edge, depth: i32, obstructions: &[Rect]) -> f64 {
    let band = edge_band(own, edge, depth);
    if band.is_empty() {
        return 0.0;
    }
    let clipped: Vec<Rect> = obstructions
        .iter()
        .filter_map(|o| o.intersection(&band))
        .collect();
    union_area(&clipped) as f64 / band.area() as f64
}

/// Exact area of a union of rectangles (coordinate compression; fine for the
/// handful of windows on a desktop).
pub fn union_area(rects: &[Rect]) -> i64 {
    let mut xs: Vec<i32> = rects.iter().flat_map(|r| [r.left, r.right]).collect();
    let mut ys: Vec<i32> = rects.iter().flat_map(|r| [r.top, r.bottom]).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    let mut area = 0i64;
    for wx in xs.windows(2) {
        for wy in ys.windows(2) {
            let cell = Rect::new(wx[0], wy[0], wx[1], wy[1]);
            if rects.iter().any(|r| r.intersection(&cell) == Some(cell)) {
                area += cell.area();
            }
        }
    }
    area
}

/// Which side should hold the Studio's navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Keep navigation on the left.
    Left,
    /// Move navigation to the right.
    Right,
}

/// Recommend the navigation side: switch from `current` only if the current side is
/// at least `threshold` obstructed and the other side is clearly less obstructed
/// (hysteresis avoids flapping).
pub fn recommend_side(
    own: &Rect,
    nav_width: i32,
    obstructions: &[Rect],
    current: Side,
    threshold: f64,
) -> Side {
    let left = edge_obstruction(own, Edge::Left, nav_width, obstructions);
    let right = edge_obstruction(own, Edge::Right, nav_width, obstructions);
    match current {
        Side::Left if left >= threshold && right + 0.1 < left => Side::Right,
        Side::Right if right >= threshold && left + 0.1 < right => Side::Left,
        other => other,
    }
}

/// A visible top-level window owned by another process. No title or content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalWindow {
    /// Bounds in physical screen pixels (visible frame, without drop shadow).
    pub bounds: Rect,
    /// Window class name (an implementation identifier, not user content).
    pub class_name: String,
    /// Executable file name of the owning process, e.g. `Zoom.exe`, if readable.
    pub process_name: Option<String>,
}

/// Source of window geometry.
pub trait WindowGeometryProvider {
    /// Visible, non-minimized top-level windows other than the Studio's own.
    fn external_windows(&self) -> Result<Vec<ExternalWindow>, String>;
}

/// The platform provider, if this platform has one (Windows only).
#[cfg(windows)]
pub fn system_provider() -> Option<Box<dyn WindowGeometryProvider>> {
    Some(Box::new(win32::Win32Provider::new()))
}

/// The platform provider, if this platform has one (Windows only).
#[cfg(not(windows))]
pub fn system_provider() -> Option<Box<dyn WindowGeometryProvider>> {
    None
}

#[cfg(windows)]
mod win32 {
    //! Win32 enumeration: EnumWindows → IsWindowVisible / IsIconic / DWMWA_CLOAKED
    //! filters → DWMWA_EXTENDED_FRAME_BOUNDS (fallback GetWindowRect) → class name and
    //! process image name. Read-only; no window is modified.

    use super::{ExternalWindow, Rect, WindowGeometryProvider};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible,
    };

    pub struct Win32Provider;

    impl Win32Provider {
        pub fn new() -> Self {
            Self
        }
    }

    struct Collect {
        own_pid: u32,
        out: Vec<ExternalWindow>,
    }

    fn wide_to_string(buf: &[u16]) -> String {
        String::from_utf16_lossy(buf)
    }

    /// SAFETY: `hwnd` comes from EnumWindows; the out-pointers reference live locals.
    unsafe fn bounds(hwnd: HWND) -> Option<Rect> {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut r as *mut RECT as *mut _,
                std::mem::size_of::<RECT>() as u32,
            )
        };
        if hr != 0 && unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
            return None;
        }
        let rect = Rect::new(r.left, r.top, r.right, r.bottom);
        (!rect.is_empty()).then_some(rect)
    }

    /// SAFETY: the handle is closed on every path; buffers are sized as declared.
    unsafe fn process_name(pid: u32) -> Option<String> {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
        };
        unsafe { CloseHandle(h) };
        if ok == 0 {
            return None;
        }
        let path = wide_to_string(&buf[..len as usize]);
        // Keep only the executable name, never the directory.
        path.rsplit(['\\', '/']).next().map(str::to_string)
    }

    /// SAFETY: `lparam` is the `&mut Collect` passed to EnumWindows below, which
    /// outlives the synchronous enumeration.
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        let state = unsafe { &mut *(lparam as *mut Collect) };
        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return 1;
        }
        let mut cloaked: u32 = 0;
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            )
        };
        if hr == 0 && cloaked != 0 {
            return 1;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == state.own_pid {
            return 1;
        }
        let Some(rect) = (unsafe { bounds(hwnd) }) else {
            return 1;
        };
        let mut class = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
        state.out.push(ExternalWindow {
            bounds: rect,
            class_name: wide_to_string(&class[..n.max(0) as usize]),
            process_name: unsafe { process_name(pid) },
        });
        1
    }

    impl WindowGeometryProvider for Win32Provider {
        fn external_windows(&self) -> Result<Vec<ExternalWindow>, String> {
            let mut state = Collect {
                own_pid: unsafe { GetCurrentProcessId() },
                out: Vec::new(),
            };
            let ok = unsafe { EnumWindows(Some(visit), &mut state as *mut Collect as LPARAM) };
            if ok == 0 {
                return Err("EnumWindows failed".into());
            }
            Ok(state.out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: Rect = Rect::new(100, 100, 1100, 800);

    #[test]
    fn rect_basics() {
        assert_eq!(OWN.area(), 1000 * 700);
        assert_eq!(
            OWN.intersection(&Rect::new(0, 0, 150, 120)),
            Some(Rect::new(100, 100, 150, 120))
        );
        assert_eq!(
            OWN.intersection(&Rect::new(0, 0, 100, 100)),
            None,
            "touching edges do not overlap"
        );
        assert!(Rect::new(5, 5, 1, 1).is_empty());
    }

    #[test]
    fn edge_bands() {
        assert_eq!(
            edge_band(&OWN, Edge::Top, 50),
            Rect::new(100, 100, 1100, 150)
        );
        assert_eq!(
            edge_band(&OWN, Edge::Right, 50),
            Rect::new(1050, 100, 1100, 800)
        );
        assert_eq!(
            edge_band(&OWN, Edge::Left, 5000),
            OWN,
            "band never exceeds the window"
        );
    }

    #[test]
    fn obstruction_fractions_and_union() {
        // A toolbar across the top 40 px of the window.
        let toolbar = Rect::new(0, 90, 2000, 140);
        assert_eq!(edge_obstruction(&OWN, Edge::Top, 40, &[toolbar]), 1.0);
        assert_eq!(edge_obstruction(&OWN, Edge::Bottom, 40, &[toolbar]), 0.0);
        // Two overlapping obstructions are not double-counted.
        let a = Rect::new(100, 100, 150, 450);
        let b = Rect::new(100, 300, 150, 800);
        let f = edge_obstruction(&OWN, Edge::Left, 50, &[a, b]);
        assert!((f - 1.0).abs() < 1e-12, "{f}");
        assert_eq!(union_area(&[a, b]), 50 * 700);
        assert_eq!(union_area(&[]), 0);
        // Half of the left band.
        let half = Rect::new(0, 100, 150, 450);
        assert!((edge_obstruction(&OWN, Edge::Left, 50, &[half]) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn side_recommendation_has_hysteresis() {
        let left_toolbar = Rect::new(80, 100, 160, 800);
        assert_eq!(
            recommend_side(&OWN, 60, &[left_toolbar], Side::Left, 0.3),
            Side::Right
        );
        // Already on the right and the right is clear: stay.
        assert_eq!(
            recommend_side(&OWN, 60, &[left_toolbar], Side::Right, 0.3),
            Side::Right
        );
        // Both sides equally obstructed: do not move.
        let right_toolbar = Rect::new(1040, 100, 1200, 800);
        assert_eq!(
            recommend_side(&OWN, 60, &[left_toolbar, right_toolbar], Side::Left, 0.3),
            Side::Left
        );
        // Small obstruction below the threshold: do not move.
        let small = Rect::new(100, 100, 160, 150);
        assert_eq!(
            recommend_side(&OWN, 60, &[small], Side::Left, 0.3),
            Side::Left
        );
    }

    #[test]
    fn provider_availability_matches_platform() {
        assert_eq!(system_provider().is_some(), cfg!(windows));
    }
}
