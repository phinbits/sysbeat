use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use sysbeat_core::{Click, Gauge, GaugeRenderer, GaugeStyle, Image, ScreenRect};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GW_HWNDPREV, GetMessageW,
    GetWindow, GetWindowRect, HWND_MESSAGE, HWND_TOP, IsWindow, KillTimer, MA_NOACTIVATE, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer,
    SetWindowPos, WM_APP, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_POWERBROADCAST, WM_RBUTTONUP,
    WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW,
};
use windows_sys::core::{PCWSTR, w};

use crate::away::{self, Away};
use crate::surface::present;
use crate::taskbar::{Taskbar, child, height, is_light};

const HOST_CLASS: PCWSTR = w!("SysbeatStripHost");
const STRIP_CLASS: PCWSTR = w!("SysbeatStrip");
const WM_GAUGES: u32 = WM_APP;
const WM_STOP: u32 = WM_APP + 1;
/// Explorer announces neither a re-layout nor its own restart to a child window, so poll.
const FOLLOW_TASKBAR_MS: u32 = 1000;
const FOLLOW_TIMER: usize = 1;

/// Gets the pointer's x, or nothing for a right-click, the strip and its pixels per point.
type OnClick = Box<dyn Fn(Option<i32>, ScreenRect, f32)>;

/// The running strip. It lives on its own thread; dropping it removes it from the taskbar.
pub struct Strip {
    host: isize,
    gauges: Arc<Mutex<Vec<Gauge>>>,
    placed: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Strip {
    pub fn new(
        renderer: Arc<GaugeRenderer>,
        on_click: impl Fn(Click) + Send + 'static,
        on_away: impl Fn(bool) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let gauges = Arc::new(Mutex::new(Vec::new()));
        let placed = Arc::new(AtomicBool::new(false));
        let (ready, started) = channel();
        let (shared, clicked) = (gauges.clone(), gauges.clone());
        let is_placed = placed.clone();
        let on_click = move |x: Option<i32>, bounds, scale| {
            let Some(x) = x else {
                return on_click(Click::on_all(bounds));
            };
            let gauges = clicked.lock().unwrap_or_else(PoisonError::into_inner);
            on_click(Click::at(x, bounds, (&gauges, scale)));
        };
        let thread = std::thread::Builder::new()
            .name("taskbar-strip".into())
            .spawn(move || {
                VIEW.set(Some(View::new(renderer, shared, is_placed)));
                ON_CLICK.set(Some(Box::new(on_click)));
                AWAY.set(Some(Away::new(on_away)));
                run(&ready);
            })?;
        let host = started.recv().map_err(io::Error::other)??;
        Ok(Self {
            host,
            gauges,
            placed,
            thread: Some(thread),
        })
    }

    /// Without gauges the strip leaves the taskbar.
    pub fn set(&self, gauges: Vec<Gauge>) {
        *self.gauges.lock().unwrap_or_else(PoisonError::into_inner) = gauges;
        self.post(WM_GAUGES);
    }

    /// Whether the taskbar has it. Not when docked left or right.
    pub fn is_placed(&self) -> bool {
        self.placed.load(Ordering::Relaxed)
    }

    /// Its part of the screen, while the taskbar has it.
    pub fn rect(&self) -> Option<ScreenRect> {
        let taskbar = Taskbar::find().filter(|_| self.is_placed())?;
        child(taskbar.hwnd, STRIP_CLASS).map(screen_rect)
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
    static AWAY: RefCell<Option<Away>> = const { RefCell::new(None) };
}

fn run(ready: &Sender<io::Result<isize>>) {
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
        if host.is_null() || SetTimer(host, FOLLOW_TIMER, FOLLOW_TASKBAR_MS, None) == 0 {
            return Err(io::Error::last_os_error());
        }
        if let Err(error) = away::register(host) {
            eprintln!("sysbeat: no telling when the user is away: {error}");
        }
        Ok(host as isize)
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_TIMER | WM_GAUGES => {
            let gauges = VIEW.with_borrow_mut(|view| view.as_mut().is_some_and(View::refresh));
            let away = AWAY.with_borrow(|away| away.as_ref().is_some_and(Away::is_on));
            // Without gauges there is nothing to keep in place.
            if !gauges || message == WM_GAUGES {
                follow_taskbar(hwnd, gauges && !away);
            }
            0
        }
        WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
            // SAFETY: the system sent this message.
            if let Some((cause, on)) = unsafe { away::cause(message, w, l) } {
                let away = AWAY.with_borrow(|away| away.as_ref().is_some_and(|a| a.set(cause, on)));
                follow_taskbar(hwnd, !away);
            }
            1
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

fn follow_taskbar(host: HWND, on: bool) {
    // SAFETY: `host` is a window of this thread. Without a procedure the timer sends it messages.
    unsafe {
        if on {
            SetTimer(host, FOLLOW_TIMER, FOLLOW_TASKBAR_MS, None);
        } else {
            KillTimer(host, FOLLOW_TIMER);
        }
    }
}

/// Never touches `VIEW`: creating, moving and destroying the strip sends messages here while
/// `VIEW` is borrowed.
unsafe extern "system" fn strip_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let bounds = screen_rect(hwnd);
            ON_CLICK.with_borrow(|on_click| {
                if let Some(on_click) = on_click {
                    // The low word is the pointer's x within the strip, signed.
                    let x = bounds[0] + i32::from(l as i16);
                    on_click((message == WM_LBUTTONUP).then_some(x), bounds, scale(hwnd));
                }
            });
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // SAFETY: forwards the arguments unchanged.
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

fn screen_rect(hwnd: HWND) -> ScreenRect {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out pointer.
    unsafe { GetWindowRect(hwnd, &mut r) };
    [r.left, r.top, r.right - r.left, r.bottom - r.top]
}

/// Pixels per point.
fn scale(hwnd: HWND) -> f32 {
    // SAFETY: takes any handle; returns 0 for an invalid one.
    unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0
}

/// The strip window and what it last drew.
struct View {
    renderer: Arc<GaugeRenderer>,
    gauges: Arc<Mutex<Vec<Gauge>>>,
    placed: Arc<AtomicBool>,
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
    fn new(
        renderer: Arc<GaugeRenderer>,
        gauges: Arc<Mutex<Vec<Gauge>>>,
        placed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            renderer,
            gauges,
            placed,
            window: None,
            drawn: None,
            narrowed: false,
        }
    }

    /// Returns whether there are any gauges.
    fn refresh(&mut self) -> bool {
        let gauges = self
            .gauges
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let any = !gauges.is_empty();
        let taskbar = any.then(Taskbar::find).flatten();
        let placed = match taskbar {
            Some(taskbar) => self
                .draw(&taskbar, gauges)
                .inspect_err(|error| eprintln!("sysbeat: taskbar strip: {error}"))
                .is_ok(),
            None => {
                self.remove();
                false
            }
        };
        self.placed.store(placed, Ordering::Relaxed);
        any
    }

    fn draw(&mut self, taskbar: &Taskbar, gauges: Vec<Gauge>) -> io::Result<()> {
        let hwnd = self.embed(taskbar)?;
        let style = GaugeStyle {
            height: height(&taskbar.client) as u32,
            scale: scale(taskbar.hwnd),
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
        let placed = self.place(taskbar, size);
        if placed.is_err() {
            // The next try must know the size again.
            self.drawn = None;
        }
        placed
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
