// SPDX-License-Identifier: GPL-3.0-only
//! All windows and callbacks live on the UI thread. Controls own their text.
use super::*;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::EnableWindow},
};
const TRAY: u32 = WM_APP + 1;
const TBM_GETPOS: u32 = WM_USER;
const SLIDER: i32 = 20;
const TITLE: i32 = 21;
const LEVEL: i32 = 22;
const LIMIT: i32 = 23;
const DATES: i32 = 24;
const NOTE: i32 = 25;
const RISK: i32 = 26;
const INFO: i32 = 27;
const ACTIONS: [(i32, &str, &str); 8] = [
    (1, "Open OptiCharge", "open"),
    (2, "Charge to full now", "once100"),
    (3, "Charge to 80% once", "once80"),
    (4, "Return to daily limit", "cancel"),
    (5, "Pause schedule", "pause"),
    (6, "Diagnostics", "info"),
    (7, "Exit tray", "exit"),
    (8, "Install and save", "save"),
];
unsafe fn set(h: HWND, id: i32, msg: &str) {
    SetWindowTextW(GetDlgItem(h, id), wide(msg).as_ptr());
}
unsafe fn pos(h: HWND) -> isize {
    SendMessageW(GetDlgItem(h, SLIDER), TBM_GETPOS, 0, 0)
}
unsafe fn selection(h: HWND) {
    set(h, LIMIT, &format!("Daily limit     {}%", pos(h)))
}
unsafe fn refresh(h: HWND, initial: bool) {
    let b = System.battery();
    let loaded = engine::load(&path());
    let state = loaded.as_ref().ok().and_then(|s| s.as_ref());
    let target = state
        .map(|s| format!("Target {}%", s.p.target()))
        .unwrap_or_else(|| "Preview".into());
    set(
        h,
        LEVEL,
        &format!(
            "{}    {}     ·     {target}",
            engine::percent(b.level),
            b.status
        ),
    );
    let pref = if b.limit > 0 {
        format!("{}%", b.limit)
    } else {
        "Unavailable".into()
    };
    set(
        h,
        INFO,
        &format!(
            "Estimated health   {}           MyASUS setting   {pref}",
            b.health
        ),
    );
    set(h, DATES, &engine::schedule(state));
    let note = match &loaded {
        Err(e) => e.to_string(),
        Ok(_) => fs::read_to_string(base().join("last-error.txt"))
            .unwrap_or_else(|_| engine::note(&b, state)),
    };
    set(h, NOTE, &note);
    set(
        h,
        8,
        if base().join("OptiCharge.exe").exists() {
            "Save limit"
        } else {
            "Install and save"
        },
    );
    set(
        h,
        5,
        if state.is_some_and(|s| !s.p.auto) {
            "Resume schedule"
        } else {
            "Pause schedule"
        },
    );
    if initial {
        SendMessageW(
            GetDlgItem(h, SLIDER),
            TBM_SETPOS,
            1,
            state.map_or(60, |s| s.p.base) as isize,
        );
        selection(h)
    }
    for id in [2, 3, 4, 5, 8] {
        let enabled = loaded.is_ok()
            && b.problem.is_empty()
            && (id == 8
                || state.is_some_and(|s| match id {
                    2 => s.p.base < 100 && b.level < 100,
                    3 => s.p.base < 80 && b.level < 80,
                    4 => s.p.boost > 0,
                    _ => true,
                }));
        EnableWindow(GetDlgItem(h, id), enabled as i32);
    }
}
unsafe fn open(h: HWND) {
    refresh(h, true);
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
}
unsafe fn act(h: HWND, id: i32) {
    let Some((_, _, cmd)) = ACTIONS.iter().find(|x| x.0 == id) else {
        return;
    };
    let state = engine::load(&path()).unwrap_or_default();
    match *cmd {
        "open" => open(h),
        "exit" => {
            DestroyWindow(h);
        }
        "info" => {
            let info = engine::summary(&System.battery(), state.as_ref());
            MessageBoxW(h,wide(&format!("{info}\n\nHealth compares full-charge and design capacity. The stored MyASUS setting is not a firmware readback.\n\nUse OptiCharge at your own risk. Verify where charging stops.")).as_ptr(),w!("OptiCharge diagnostics"),MB_OK);
        }
        _ => {
            let val = pos(h).to_string();
            let action = match *cmd {
                "save" => &val,
                "pause" if state.is_some_and(|s| !s.p.auto) => "auto",
                other => other,
            };
            if let Err(e) = setup::request(action) {
                error(&e.to_string())
            }
            refresh(h, true);
        }
    }
}
unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let state = engine::load(&path()).unwrap_or_default();
    for (id, label, _) in &ACTIONS[..7] {
        if matches!(id, 2 | 6) {
            AppendMenuW(m, MF_SEPARATOR, 0, null());
        }
        let label = if *id == 5 && state.as_ref().is_some_and(|s| !s.p.auto) {
            "Resume schedule"
        } else {
            label
        };
        let flags = if (2..=5).contains(id)
            && windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(h, *id))
                == 0
        {
            MF_GRAYED
        } else {
            MF_STRING
        };
        AppendMenuW(m, flags, *id as usize, wide(label).as_ptr());
    }
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    SetForegroundWindow(h);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
    DestroyMenu(m);
    if id != 0 {
        act(h, id);
    }
}
unsafe fn notify(h: HWND, op: u32) -> bool {
    let mut item = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: GetClassLongPtrW(h, GCLP_HICON) as HICON,
        ..Default::default()
    };
    let tip = wide("OptiCharge");
    item.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(op, &item) != 0
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_CTLCOLORSTATIC => {
            let color = match GetDlgCtrlID(lp as HWND) {
                TITLE | LIMIT => 0x695600,
                LEVEL => 0x352815,
                _ => 0x635443,
            };
            SetTextColor(wp as HDC, color);
            SetBkColor(wp as HDC, 0xffffff);
            return GetStockObject(WHITE_BRUSH) as isize;
        }
        WM_HSCROLL => selection(h),
        WM_COMMAND if GetWindowLongPtrW(h, GWLP_USERDATA) != -1 => act(h, (wp & 0xffff) as i32),
        WM_TIMER if wp == 2 => {
            DestroyWindow(h);
        }
        WM_TIMER => {
            if IsWindowVisible(h) != 0 {
                refresh(h, false)
            }
        }
        TRAY => match lp as u32 {
            WM_LBUTTONUP => open(h),
            WM_RBUTTONUP => {
                refresh(h, false);
                menu(h)
            }
            _ => (),
        },
        WM_CLOSE => {
            if path().is_file() && GetWindowLongPtrW(h, GWLP_USERDATA) == 1 {
                ShowWindow(h, SW_HIDE);
            } else {
                DestroyWindow(h);
            }
        }
        WM_DESTROY => {
            if GetWindowLongPtrW(h, GWLP_USERDATA) == 1 {
                notify(h, NIM_DELETE);
            }
            PostQuitMessage(0);
        }
        _ if msg >= 0xc000
            && msg == RegisterWindowMessageW(w!("TaskbarCreated"))
            && GetWindowLongPtrW(h, GWLP_USERDATA) == 1 =>
        {
            notify(h, NIM_ADD);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}
pub fn run(cmd: &str) -> Result<()> {
    let test = cmd == "--ui-test";
    // SAFETY: pointer arguments last through each synchronous Win32 call. Objects
    // used by the window stay alive until the message loop ends.
    unsafe {
        let class = if test {
            w!("OptiChargePreviewTest")
        } else {
            w!("OptiChargeNative")
        };
        let existing = FindWindowW(class, null());
        if !existing.is_null() {
            if cmd.is_empty() {
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            return Ok(());
        }
        let ctl = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&ctl);
        let data = &include_bytes!("../../windows/src/OptiCharge.ico")[22..];
        let icon = CreateIconFromResourceEx(
            data.as_ptr(),
            data.len() as u32,
            1,
            0x30000,
            32,
            32,
            LR_DEFAULTCOLOR,
        );
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: class,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetStockObject(WHITE_BRUSH) as _,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 492,
            bottom: 452,
        };
        AdjustWindowRect(&mut rect, style, 0);
        let h = CreateWindowExW(
            0,
            class,
            w!("OptiCharge"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let fonts = [(-15, 400), (-16, 600), (-23, 600), (-14, 400)].map(|(size, weight)| {
            CreateFontW(
                size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI"),
            )
        });
        let child = |id: i32, label: &str, x, y, width, height, font: usize| -> Result<()> {
            let (name, extra) = match id {
                SLIDER => (TRACKBAR_CLASSW, WS_TABSTOP | TBS_NOTICKS),
                1..=8 => (w!("BUTTON"), WS_TABSTOP),
                _ => (w!("STATIC"), 0),
            };
            let c = CreateWindowExW(
                0,
                name,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | extra,
                x,
                y,
                width,
                height,
                h,
                id as _,
                inst,
                null(),
            );
            if c.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            SendMessageW(c, WM_SETFONT, fonts[font] as usize, 0);
            Ok(())
        };
        child(TITLE, "OPTICHARGE     /     BATTERY", 24, 19, 325, 22, 1)?;
        child(6, "Diagnostics", 355, 14, 113, 30, 3)?;
        child(LEVEL, "", 24, 52, 450, 40, 2)?;
        child(INFO, "", 24, 94, 448, 24, 0)?;
        child(LIMIT, "", 24, 139, 250, 23, 1)?;
        child(SLIDER, "", 19, 170, 302, 34, 0)?;
        SendMessageW(GetDlgItem(h, SLIDER), TBM_SETRANGE, 1, (100 << 16) | 40);
        child(8, "", 331, 161, 137, 38, 0)?;
        child(27, "40%", 24, 200, 80, 20, 3)?;
        child(28, "100%", 278, 200, 60, 20, 3)?;
        child(29, "Next checks   ·   UTC", 24, 240, 250, 22, 1)?;
        child(5, "", 315, 235, 153, 32, 3)?;
        child(DATES, "", 24, 272, 444, 24, 0)?;
        child(NOTE, "", 24, 298, 444, 43, 3)?;
        for (i, (id, label, _)) in ACTIONS[1..4].iter().enumerate() {
            child(*id, label, 24 + (i as i32) * 150, 350, 144, 38, 3)?;
        }
        child(RISK,"Use at your own risk. As the device owner, verify compatibility and check where charging stops.",24,400,445,46,3)?;
        refresh(h, true);
        if test {
            if !(40..=100).contains(&pos(h))
                || GetWindowTextLengthW(GetDlgItem(h, LEVEL)) == 0
                || icon.is_null()
            {
                return Err("Preview validation failed.".into());
            }
            SetWindowLongPtrW(h, GWLP_USERDATA, -1);
            SetWindowPos(
                h,
                null_mut(),
                -30000,
                -30000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            SetTimer(h, 2, 5000, None);
        } else {
            let tray = notify(h, NIM_ADD);
            SetWindowLongPtrW(h, GWLP_USERDATA, tray as isize);
            if cmd.is_empty() || !tray {
                ShowWindow(h, SW_SHOW);
            }
            SetTimer(h, 1, 30000, None);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for f in fonts {
            DeleteObject(f);
        }
        DestroyIcon(icon);
    }
    Ok(())
}
