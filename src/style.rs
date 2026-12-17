use super::*;
use windows_sys::Win32::Foundation::RECT;
const BG: u32 = 0x1d1410;
const ZONE: u32 = 0x322419;
const PANEL: u32 = 0x2b1f19;
const MINT: u32 = 0xc1e161;
const TEXT: u32 = 0xfbf6f3;
const SUB: u32 = 0xcdb8aa;
const BTN: u32 = 0x503b30;
unsafe fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    r
}
unsafe fn txt(
    dc: HDC,
    s: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    size: i32,
    bold: bool,
    c: u32,
    align: u32,
) {
    let f = CreateFontW(
        -size,
        0,
        0,
        0,
        if bold { 600 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as _);
    SetTextColor(dc, c);
    let mut r = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
unsafe fn block(dc: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, fill: u32, edge: u32) {
    let p = SelectObject(dc, GetStockObject(DC_PEN));
    let b = SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCPenColor(dc, edge);
    SetDCBrushColor(dc, fill);
    RoundRect(dc, x, y, x + w, y + h, r * 2, r * 2);
    SelectObject(dc, p);
    SelectObject(dc, b);
}
unsafe fn opened(h: HWND) -> bool {
    GetWindowLongW(GetDlgItem(h, 10), GWL_STYLE) & WS_VISIBLE as i32 != 0
}
pub unsafe fn layout(h: HWND) {
    let r = rect(h);
    let (w, b) = (r.right, r.bottom);
    let m = w / 2;
    let d = if opened(h) { 52 } else { 0 };
    for (id, x, y, width, height) in [
        (12, m - 153, 163, 148, 38),
        (13, m + 5, 163, 148, 38),
        (10, m - 239, 222, 266, 23),
        (19, m + 44, 215, 86, 37),
        (11, m + 138, 215, 108, 37),
        (14, w - 124, 235 + d, 96, 30),
        (15, 40, 283 + d, w - 80, (b - 430 - d).max(10)),
        (1, w - 251, b - 67, 223, 45),
    ] {
        SetWindowPos(
            GetDlgItem(h, id),
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    InvalidateRect(h, null(), 1);
}
pub unsafe fn path(h: HWND, show: bool) {
    for id in [10, 11, 19] {
        ShowWindow(GetDlgItem(h, id), if show { SW_SHOW } else { SW_HIDE });
    }
    layout(h);
    if show {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(h, 10));
        SendDlgItemMessageW(h, 10, EM_SETSEL, 0, -1);
    }
}
pub unsafe fn refresh(h: HWND) {
    let has = SendDlgItemMessageW(h, 15, LB_GETCOUNT, 0, 0) > 0;
    ShowWindow(GetDlgItem(h, 15), if has { SW_SHOW } else { SW_HIDE });
    for id in [1, 14] {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(h, id), has as _);
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dest = BeginPaint(h, &mut ps);
    let dc = CreateCompatibleDC(dest);
    let r = rect(h);
    let (w, b) = (r.right, r.bottom);
    let bitmap = CreateCompatibleBitmap(dest, w, b);
    let old = SelectObject(dc, bitmap);
    let m = w / 2;
    let d = if opened(h) { 52 } else { 0 };
    let count = SendDlgItemMessageW(h, 15, LB_GETCOUNT, 0, 0).max(0);
    block(dc, 0, 0, w + 1, b + 1, 0, BG, BG);
    block(dc, 28, 22, 42, 42, 10, MINT, MINT);
    let pen = CreatePen(PS_SOLID, 2, 0x302310);
    let prev = SelectObject(dc, pen);
    for y in [37, 43, 49] {
        MoveToEx(dc, 38, y, null_mut());
        LineTo(dc, 49, y + 6);
        LineTo(dc, 60, y);
    }
    MoveToEx(dc, 38, 37, null_mut());
    LineTo(dc, 49, 31);
    LineTo(dc, 60, 37);
    SelectObject(dc, prev);
    DeleteObject(pen);
    for (s, x, c) in [("DXF", 84, TEXT), ("→", 143, MINT), ("PDF", 178, TEXT)] {
        txt(dc, s, x, 20, 60, 44, 27, true, c, 0)
    }
    block(dc, 28, 82, w - 56, 138 + d, 14, ZONE, 0x6a5639);
    txt(
        dc,
        "Перетащите DXF-файлы или папку в окно",
        36,
        96,
        w - 72,
        29,
        19,
        true,
        TEXT,
        DT_CENTER,
    );
    txt(
        dc,
        "Поиск включает вложенные папки",
        36,
        125,
        w - 72,
        26,
        14,
        false,
        SUB,
        DT_CENTER,
    );
    if d > 0 {
        block(dc, m - 246, 215, 280, 37, 7, BG, MINT);
    }
    txt(
        dc,
        &format!("В очереди   ·   {count}"),
        28,
        235 + d,
        250,
        30,
        14,
        true,
        TEXT,
        0,
    );
    block(dc, 28, 276 + d, w - 56, b - 415 - d, 10, PANEL, PANEL);
    if count == 0 {
        txt(
            dc,
            "Здесь появятся выбранные чертежи",
            28,
            276 + d,
            w - 56,
            b - 415 - d,
            14,
            false,
            SUB,
            DT_CENTER,
        )
    }
    let mut buf = [0; 512];
    let len = GetDlgItemTextW(h, 16, buf.as_mut_ptr(), 512);
    let status = String::from_utf16_lossy(&buf[..len as usize]);
    let (pct, desc) = status.split_once('%').unwrap_or(("0", &status));
    txt(
        dc,
        desc.trim(),
        28,
        b - 127,
        w - 124,
        26,
        14,
        false,
        TEXT,
        0,
    );
    txt(
        dc,
        &format!("{pct} %"),
        w - 92,
        b - 127,
        64,
        26,
        14,
        true,
        MINT,
        DT_RIGHT,
    );
    block(dc, 28, b - 92, w - 56, 6, 3, BTN, BTN);
    let filled = (w - 56) * pct.parse::<i32>().unwrap_or(0) / 100;
    if filled > 0 {
        block(dc, 28, b - 92, filled, 6, 3, MINT, MINT)
    }
    txt(
        dc,
        "PDF сохраняются рядом с чертежами",
        28,
        b - 67,
        w - 291,
        45,
        14,
        false,
        SUB,
        0,
    );
    BitBlt(dest, 0, 0, w, b, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    EndPaint(h, &ps);
}
pub unsafe fn item(d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let r = d.rcItem;
    let w = r.right - r.left;
    let b = r.bottom - r.top;
    if d.CtlID == 15 {
        if d.itemID == u32::MAX {
            return;
        }
        let i = d.itemID as usize;
        let n = SendMessageW(d.hwndItem, LB_GETTEXTLEN, i, 0);
        if n < 0 {
            return;
        }
        let mut buf = vec![0; n as usize + 1];
        SendMessageW(d.hwndItem, LB_GETTEXT, i, buf.as_mut_ptr() as _);
        let s = String::from_utf16_lossy(&buf[..n as usize]);
        let (state, file) = s.split_once("   •   ").unwrap_or(("В очереди", &s));
        let p = Path::new(file);
        let y = r.top;
        let bg = if d.itemState & ODS_SELECTED != 0 {
            ZONE
        } else {
            PANEL
        };
        block(dc, 0, y, w, b, 0, bg, bg);
        let color = match state {
            "Готово" => MINT,
            "В очереди" => SUB,
            _ => 0x8992ff,
        };
        let tw = if color == 0x8992ff { w / 2 } else { 104 };
        txt(
            dc,
            &p.file_name().unwrap_or_default().to_string_lossy(),
            5,
            y + 5,
            w - tw - 15,
            21,
            14,
            true,
            TEXT,
            0,
        );
        txt(
            dc,
            &p.parent().unwrap_or(Path::new("")).to_string_lossy(),
            5,
            y + 26,
            w - tw - 15,
            19,
            12,
            false,
            SUB,
            0,
        );
        txt(dc, state, w - tw - 5, y, tw, b, 14, false, color, DT_RIGHT);
        return;
    }
    let mut buf = [0; 128];
    let n = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), 128);
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    let parent = if matches!(d.CtlID, 1 | 14) { BG } else { ZONE };
    let accent = matches!(d.CtlID, 1 | 11);
    let disabled = d.itemState & ODS_DISABLED != 0;
    let bg = match (accent, disabled, d.itemState & ODS_SELECTED != 0) {
        (true, true, _) => 0x655f35,
        (true, false, true) => 0xaac849,
        (true, _, _) => MINT,
        (_, _, true) => 0x685040,
        _ if d.CtlID == 14 => 0x352720,
        _ => BTN,
    };
    block(dc, 0, 0, w, b, 0, parent, parent);
    block(
        dc,
        0,
        0,
        w,
        b,
        8,
        bg,
        if d.itemState & ODS_FOCUS != 0 && !disabled {
            SUB
        } else {
            bg
        },
    );
    txt(
        dc,
        &s,
        0,
        0,
        w,
        b,
        14,
        true,
        if accent {
            0x302310
        } else if disabled {
            0x89796a
        } else {
            TEXT
        },
        DT_CENTER,
    );
}
