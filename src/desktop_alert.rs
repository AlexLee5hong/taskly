//! Native reminder window: never depends on redraws of the main viewport.
use super::*;
use std::{
    cell::Cell,
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    },
};

#[derive(Clone, PartialEq)]
struct Alert {
    id: Id,
    at: NaiveDateTime,
    title: String,
    when: String,
    persistent: bool,
}
impl Alert {
    fn from_task(t: &Task) -> Option<Self> {
        Some(Self {
            id: t.id,
            at: t.reminder_at()?,
            title: t.title.clone(),
            when: schedule::summary(t),
            persistent: t.persistent,
        })
    }
}
#[derive(Copy, Clone)]
enum Action {
    View,
    Later,
    Dismiss,
}
struct Reply {
    id: Id,
    at: NaiveDateTime,
    action: Action,
    clicked: NaiveDateTime,
}
pub(super) struct Service {
    send: mpsc::Sender<Vec<Alert>>,
    recv: mpsc::Receiver<Reply>,
    failed: bool,
}
impl Service {
    fn start(ctx: Context) -> Self {
        let (send, rx) = mpsc::channel();
        let (tx, recv) = mpsc::channel();
        let failed = std::thread::Builder::new()
            .name("taskly-reminders".into())
            .spawn(move || {
                run(rx, tx, &ctx);
                ctx.request_repaint();
            })
            .is_err();
        Self { send, recv, failed }
    }
}
impl App {
    pub(super) fn desktop_alerts(&mut self, ctx: &Context, mut changed: bool) -> bool {
        changed |= self.alerts.is_none();
        let service = self
            .alerts
            .get_or_insert_with(|| Service::start(ctx.clone()));
        if service.failed {
            return false;
        }
        let mut view = None;
        loop {
            let reply = match service.recv.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    service.failed = true;
                    return false;
                }
            };
            changed = true;
            // A queued click must not acknowledge a rescheduled or removed task.
            if self.data.get(reply.id).and_then(Task::reminder_at) != Some(reply.at) {
                continue;
            }
            let t = self.data.edit(reply.id);
            match reply.action {
                Action::Later => t.snooze = Some(reply.clicked + chrono::Duration::minutes(5)),
                Action::View | Action::Dismiss => {
                    t.notified = true;
                    t.snooze = None;
                    if matches!(reply.action, Action::View) {
                        view = Some(reply.id);
                    }
                }
            }
        }
        if changed
            && service
                .send
                .send(
                    self.data
                        .tasks
                        .iter()
                        .filter_map(Alert::from_task)
                        .collect(),
                )
                .is_err()
        {
            service.failed = true;
            return false;
        }
        if let Some(id) = view {
            self.select(id);
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        true
    }
}
fn due(alerts: &[Alert], now: NaiveDateTime) -> Vec<&Alert> {
    let mut list: Vec<_> = alerts.iter().filter(|a| a.at <= now).collect();
    list.sort_by_key(|a| std::cmp::Reverse((a.at, a.id)));
    list
}
fn run(rx: mpsc::Receiver<Vec<Alert>>, tx: mpsc::Sender<Reply>, ctx: &Context) {
    let mut alerts = Vec::new();
    let mut popup: Option<Popup> = None;
    let mut last = Instant::now();
    loop {
        let timeout = if popup.is_some() {
            Duration::from_millis(20)
        } else {
            Duration::from_millis(500)
        };
        match rx.recv_timeout(timeout) {
            Ok(items) => {
                alerts = items;
                for newer in rx.try_iter() {
                    alerts = newer;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(window) = popup.as_ref() {
            if let Some(action) = window.poll() {
                let (id, at) = (window.alert.id, window.alert.at);
                if tx
                    .send(Reply {
                        id,
                        at,
                        action,
                        clicked: Local::now().naive_local(),
                    })
                    .is_err()
                {
                    break;
                }
                alerts.retain(|a| a.id != id || a.at != at);
                popup = None;
                ctx.request_repaint();
            }
        }
        let current = due(&alerts, Local::now().naive_local());
        let Some(&first) = current.first() else {
            popup = None;
            continue;
        };
        let refresh = popup
            .as_ref()
            .is_none_or(|w| &w.alert != first || w.count != current.len())
            || (first.persistent && last.elapsed() >= Duration::from_secs(300));
        if refresh {
            drop(popup.take());
            popup = Popup::show(first, current.len());
            if popup.is_none() {
                break;
            }
            last = Instant::now();
        }
    }
}

// All window handles and message dispatch stay on this one thread.
thread_local! {static ACTION:Cell<Option<Action>>=const {Cell::new(None)};}
unsafe extern "system" fn handler(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_COMMAND | WM_CLOSE => {
            let action = if msg == WM_CLOSE {
                Action::Dismiss
            } else {
                match wp & 0xffff {
                    1 => Action::View,
                    2 => Action::Later,
                    3 => Action::Dismiss,
                    _ => return DefWindowProcW(hwnd, msg, wp, lp),
                }
            };
            ACTION.set(Some(action));
            0
        }
        WM_ERASEBKGND => {
            let dc = wp as HDC;
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            SetDCBrushColor(dc, 0x0027201c);
            FillRect(dc, &rect, GetStockObject(DC_BRUSH));
            1
        }
        WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetBkColor(dc, 0x0027201c);
            SetDCBrushColor(dc, 0x0027201c);
            SetTextColor(
                dc,
                if GetDlgCtrlID(lp as HWND) == 4 {
                    0x00ffbd89
                } else {
                    0x00f5efeb
                },
            );
            GetStockObject(DC_BRUSH) as isize
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
struct Popup {
    hwnd: HWND,
    font: HFONT,
    alert: Alert,
    count: usize,
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.font);
        }
    }
}
impl Popup {
    fn poll(&self) -> Option<Action> {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        ACTION.take()
    }
    fn show(alert: &Alert, count: usize) -> Option<Self> {
        let popup = Self::create(alert, count)?;
        unsafe {
            ShowWindow(popup.hwnd, SW_SHOWNOACTIVATE);
            UpdateWindow(popup.hwnd);
        }
        Some(popup)
    }
    fn create(alert: &Alert, count: usize) -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = w!("TasklyDesktopAlert");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(handler),
                hInstance: instance,
                lpszClassName: class,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(DC_BRUSH),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let mut work = RECT::default();
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) == 0 {
                return None;
            }
            let dpi = GetDpiForSystem().max(96) as i32;
            let px = |v: i32| (v * dpi + 48) / 96;
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Taskly 任务提醒"),
                WS_POPUP | WS_CLIPCHILDREN,
                work.right - px(380),
                work.bottom - px(196),
                px(364),
                px(180),
                null_mut(),
                null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let font = CreateFontW(
                -px(15),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Microsoft YaHei UI"),
            );
            let popup = Self {
                hwnd,
                font,
                alert: alert.clone(),
                count,
            };
            let heading = if count > 1 {
                format!("Taskly   ·   任务提醒    （共 {count} 项待处理）")
            } else {
                "Taskly   ·   任务提醒".into()
            };
            for (id, text, x, y, width, height) in [
                (4, heading.as_str(), 16, 12, 332, 24),
                (5, alert.title.as_str(), 16, 43, 332, 46),
                (6, alert.when.as_str(), 16, 93, 332, 23),
                (1, "查看任务", 16, 130, 96, 34),
                (2, "5 分钟后提醒", 120, 130, 132, 34),
                (3, "知道了", 260, 130, 88, 34),
            ] {
                let caption: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let (kind, style) = if id <= 3 {
                    (w!("BUTTON"), 0)
                } else {
                    (w!("STATIC"), 0x80 | 0x4000)
                }; // SS_NOPREFIX | SS_ENDELLIPSIS
                let child = CreateWindowExW(
                    0,
                    kind,
                    caption.as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    px(x),
                    px(y),
                    px(width),
                    px(height),
                    hwnd,
                    id as HMENU,
                    instance,
                    std::ptr::null(),
                );
                if child.is_null() {
                    return None;
                }
                SendMessageW(child, WM_SETFONT, font as usize, 1);
            }
            Some(popup)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_window_position_and_actions() {
        let alert = Alert::from_task(&Task {
            title: "测试任务".into(),
            due: read_date("2026-12-13 21:00"),
            alert: Some(0),
            ..Default::default()
        })
        .unwrap();
        let popup = Popup::create(&alert, 1).expect("create hidden desktop alert");
        unsafe {
            let mut work = RECT::default();
            let mut rect = RECT::default();
            assert_ne!(
                SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0),
                0
            );
            assert_ne!(GetWindowRect(popup.hwnd, &mut rect), 0);
            assert!(
                (0..=80).contains(&(work.right - rect.right))
                    && (0..=80).contains(&(work.bottom - rect.bottom))
            );
            assert_ne!(
                GetWindowLongW(popup.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST,
                0
            );
            for (id, action) in [(1, Action::View), (2, Action::Later), (3, Action::Dismiss)] {
                let button = GetDlgItem(popup.hwnd, id);
                assert!(!button.is_null());
                SendMessageW(button, BM_CLICK, 0, 0);
                assert_eq!(popup.poll().map(|a| a as u8), Some(action as u8));
            }
        }
    }
    #[test]
    fn desktop_queue_handles_snooze_and_overlapping_alerts() {
        let now = read_date("2026-12-13 21:00").unwrap();
        let mut t = Task {
            id: 1,
            due: Some(now),
            alert: Some(0),
            ..Default::default()
        };
        let mut list = vec![Alert::from_task(&t).unwrap()];
        assert!(due(&list, now - chrono::Duration::seconds(1)).is_empty());
        t.id = 2;
        t.snooze = Some(now + chrono::Duration::minutes(5));
        list.push(Alert::from_task(&t).unwrap());
        assert_eq!(due(&list, now).len(), 1);
        assert_eq!(
            due(&list, now + chrono::Duration::minutes(5))
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        t.notified = true;
        assert!(Alert::from_task(&t).is_none());
    }
}
