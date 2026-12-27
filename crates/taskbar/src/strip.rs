use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use sysbeat_core::{Gauge, GaugeRenderer, GaugeStyle, Image};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GW_HWNDPREV, GetMessageW,
    GetWindow, GetWindowRect, HWND_MESSAGE, HWND_TOP, IsWindow, MA_NOACTIVATE, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer, SetWindowPos,
    WM_APP, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW,
};
use windows_sys::core::{PCWSTR, w};

use crate::surface::present;
use crate::taskbar::{Taskbar, height, is_light};

const HOST_CLASS: PCWSTR = w!("SysbeatStripHost");
const STRIP_CLASS: PCWSTR = w!("SysbeatStrip");
const WM_GAUGES: u32 = WM_APP;
const WM_STOP: u32 = WM_APP + 1;
/// Explorer announces neither a re-layout nor its own restart to a child window, so poll.
const FOLLOW_TASKBAR_MS: u32 = 1000;

/// `[x, y, width, height]` in physical desktop pixels.
pub type ScreenRect = [i32; 4];

type OnClick = Box<dyn Fn(ScreenRect)>;

/// The running strip. It lives on its own thread; dropping it removes it from the taskbar.
pub struct Strip {
    host: isize,
    gauges: Arc<Mutex<Vec<Gauge>>>,
    thread: Option<JoinHandle<()>>,
}

impl Strip {
    pub fn new(
        renderer: GaugeRenderer,
        on_click: impl Fn(ScreenRect) + Send + 'static,
    ) -> io::Result<Self> {
        let gauges = Arc::new(Mutex::new(Vec::new()));
        let (ready, started) = channel();
        let shared = gauges.clone();
        let thread = std::thread::Builder::new()
            .name("taskbar-strip".into())
            .spawn(move || run(View::new(renderer, shared), Box::new(on_click), &ready))?;
        let host = started.recv().map_err(io::Error::other)??;
        Ok(Self {
            host,
            gauges,
            thread: Some(thread),
        })
    }

    pub fn set(&self, gauges: Vec<Gauge>) {
        *self.gauges.lock().unwrap_or_else(PoisonError::into_inner) = gauges;
        self.post(WM_GAUGES);
    }

    fn post(&self, message: u32) {
        // SAFETY: posting to a window that is gone fails without effect.
        unsafe { PostMessageW(self.host as HWND, message, 0, 0) };
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        self.post(WM_STOP);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!("sysbeat: taskbar strip thread panicked");
        }
    }
}

thread_local! {
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
    static ON_CLICK: RefCell<Option<OnClick>> = const { RefCell::new(None) };
}

fn run(view: View, on_click: OnClick, ready: &Sender<io::Result<isize>>) {
    VIEW.set(Some(view));
    ON_CLICK.set(Some(on_click));
    let host = create_host();
    let failed = host.is_err();
    if ready.send(host).is_err() || failed {
        return;
    }
    let mut message = MSG::default();
    // SAFETY: a standard message loop on the thread that owns the windows.
    unsafe {
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

fn create_host() -> io::Result<isize> {
    // SAFETY: the classes and names are static, and the procedures live for the whole process.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        for (name, procedure) in [(HOST_CLASS, host_proc as _), (STRIP_CLASS, strip_proc as _)] {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let host = CreateWindowExW(
            0,
            HOST_CLASS,
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        );
        if host.is_null() || SetTimer(host, 1, FOLLOW_TASKBAR_MS, None) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(host as isize)
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_TIMER | WM_GAUGES => {
            VIEW.with_borrow_mut(|view| {
                if let Some(view) = view {
                    view.refresh();
                }
            });
            0
        }
        WM_STOP => {
            if let Some(mut view) = VIEW.take() {
                view.remove();
            }
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: forwards the arguments unchanged.
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

/// Never touches `VIEW`: creating, moving and destroying the strip sends messages here while
/// `VIEW` is borrowed.
unsafe extern "system" fn strip_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONUP => {
            let mut r = RECT::default();
            // SAFETY: `r` is a valid out pointer.
            unsafe { GetWindowRect(hwnd, &mut r) };
            ON_CLICK.with_borrow(|on_click| {
                if let Some(on_click) = on_click {
                    on_click([r.left, r.top, r.right - r.left, r.bottom - r.top]);
                }
            });
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // SAFETY: forwards the arguments unchanged.
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

/// The strip window and what it last drew.
struct View {
    renderer: GaugeRenderer,
    gauges: Arc<Mutex<Vec<Gauge>>>,
    window: Option<Embedded>,
    drawn: Option<(Vec<Gauge>, GaugeStyle)>,
    /// Whether the task buttons were narrowed and must be widened again.
    narrowed: bool,
}

struct Embedded {
    hwnd: HWND,
    parent: HWND,
    at: [i32; 4],
}

impl View {
    fn new(renderer: GaugeRenderer, gauges: Arc<Mutex<Vec<Gauge>>>) -> Self {
        Self {
            renderer,
            gauges,
            window: None,
            drawn: None,
            narrowed: false,
        }
    }

    fn refresh(&mut self) {
        let gauges = self
            .gauges
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(taskbar) = Taskbar::find() else {
            self.remove();
            return;
        };
        if gauges.is_empty() {
            return;
        }
        if let Err(error) = self.draw(&taskbar, gauges) {
            eprintln!("sysbeat: taskbar strip: {error}");
        }
    }

    fn draw(&mut self, taskbar: &Taskbar, gauges: Vec<Gauge>) -> io::Result<()> {
        let hwnd = self.embed(taskbar)?;
        let style = GaugeStyle {
            height: height(&taskbar.client) as u32,
            // SAFETY: takes any handle; returns 0 for an invalid one.
            scale: unsafe { GetDpiForWindow(taskbar.hwnd) }.max(96) as f32 / 96.0,
            ink: if is_light() { [0; 3] } else { [255; 3] },
        };
        let current = (gauges, style);
        let mut size = self.window.as_ref().map_or([0, 0], |w| [w.at[2], w.at[3]]);
        if self.drawn.as_ref() != Some(&current) {
            let image: Image = self.renderer.strip(&current.0, style);
            present(hwnd, &image)?;
            size = [image.width as i32, image.height as i32];
            self.drawn = Some(current);
        }
        self.place(taskbar, size)
    }

    /// The strip window under the current taskbar, replacing one that died with Explorer.
    fn embed(&mut self, taskbar: &Taskbar) -> io::Result<HWND> {
        // SAFETY: takes any handle.
        let alive = |w: &&Embedded| w.parent == taskbar.hwnd && unsafe { IsWindow(w.hwnd) } != 0;
        if let Some(window) = self.window.as_ref().filter(alive) {
            return Ok(window.hwnd);
        }
        self.remove();
        // SAFETY: the class was registered by `create_host` on this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                STRIP_CLASS,
                w!("Sysbeat"),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                taskbar.hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        self.window = Some(Embedded {
            hwnd,
            parent: taskbar.hwnd,
            at: [0; 4],
        });
        Ok(hwnd)
    }

    /// Puts the strip left of the notification area and above its siblings.
    ///
    /// Windows 10 task buttons are narrowed to make room. Windows 11 has no such window, so
    /// there a taskbar full of buttons can run under the strip.
    fn place(&mut self, taskbar: &Taskbar, [width, height]: [i32; 2]) -> io::Result<()> {
        let Some(window) = &mut self.window else {
            return Ok(());
        };
        let left = taskbar.notify.left - width;
        if let Some((_, buttons)) = taskbar.buttons
            && (buttons.right > left || self.narrowed && buttons.right < left)
        {
            taskbar.resize_buttons(left);
            self.narrowed = true;
        }
        let at = [left, taskbar.client.top, width, height];
        // SAFETY: takes any handle.
        let on_top = unsafe { GetWindow(window.hwnd, GW_HWNDPREV) }.is_null();
        if at == window.at && on_top {
            return Ok(());
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // SAFETY: takes any handle.
        let moved =
            unsafe { SetWindowPos(window.hwnd, HWND_TOP, left, at[1], width, height, flags) };
        if moved == 0 {
            return Err(io::Error::last_os_error());
        }
        window.at = at;
        Ok(())
    }

    fn remove(&mut self) {
        if let Some(window) = self.window.take() {
            // SAFETY: created on this thread; fails without effect if Explorer took it down.
            unsafe { DestroyWindow(window.hwnd) };
        }
        self.drawn = None;
        if std::mem::take(&mut self.narrowed)
            && let Some(taskbar) = Taskbar::find()
        {
            taskbar.resize_buttons(taskbar.notify.left);
        }
    }
}
