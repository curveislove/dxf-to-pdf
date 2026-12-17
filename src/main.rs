#![windows_subsystem = "windows"]
mod render;
mod style;
use std::{
    env, fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{Dialogs::*, *},
        Shell::{DragAcceptFiles, DragFinish, DragQueryFileW},
        WindowsAndMessaging::*,
    },
};
#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(info: *const Browse) -> usize;
    fn SHGetPathFromIDListW(id: usize, path: *mut u16) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn OleInitialize(p: usize) -> i32;
    fn CoTaskMemFree(p: usize);
}
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(h: usize, msg: *const u16, title: *const u16, flags: u32) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dialog(s: &str, flags: u32) -> i32 {
    unsafe {
        MessageBoxW(
            0,
            wide(s).as_ptr(),
            wide("DXF → PDF").as_ptr(),
            flags | 0x10000,
        )
    }
}
#[repr(C)]
struct Browse {
    owner: usize,
    root: usize,
    display: usize,
    title: *const u16,
    flags: u32,
    callback: usize,
    param: usize,
    image: i32,
}
fn pick() -> Option<PathBuf> {
    unsafe {
        OleInitialize(0);
        let t = wide("Выберите папку с DXF. Вложенные папки тоже будут обработаны.");
        let id = SHBrowseForFolderW(&Browse {
            owner: 0,
            root: 0,
            display: 0,
            title: t.as_ptr(),
            flags: 0x51,
            callback: 0,
            param: 0,
            image: 0,
        });
        if id == 0 {
            return None;
        }
        let mut buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(id, buf.as_mut_ptr());
        CoTaskMemFree(id);
        if ok == 0 {
            dialog("Не удалось получить путь к папке", 16);
            return None;
        }
        Some(std::ffi::OsString::from_wide(&buf[..buf.iter().position(|x| *x == 0)?]).into())
    }
}
fn scan(p: &Path, v: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if p.is_dir() {
        for entry in fs::read_dir(p)? {
            let e = entry?;
            use std::os::windows::fs::MetadataExt;
            if e.metadata()?.file_attributes() & 1024 == 0 {
                scan(&e.path(), v)?
            }
        }
    } else if p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dxf")) {
        v.push(p.into())
    }
    Ok(())
}

type Event = (usize, Result<(), String>);
fn process(files: &[PathBuf], tx: mpsc::Sender<Event>) {
    let idx = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..files
            .len()
            .min(8)
            .min(thread::available_parallelism().map_or(4, |x| x.get()))
        {
            let tx = tx.clone();
            let idx = &idx;
            s.spawn(move || loop {
                let i = idx.fetch_add(1, Ordering::Relaxed);
                let Some(p) = files.get(i) else { break };
                let r = std::panic::catch_unwind(|| render::convert(p))
                    .unwrap_or_else(|_| Err("Ошибка структуры".into()));
                let _ = tx.send((i, r));
            });
        }
    });
}
#[derive(Default)]
struct Ui {
    files: Vec<PathBuf>,
    rx: Option<mpsc::Receiver<Event>>,
    done: usize,
    bad: usize,
    font: isize,
}
unsafe fn label(h: HWND, t: &str) {
    SetDlgItemTextW(h, 16, wide(t).as_ptr());
    InvalidateRect(h, null(), 0);
}
unsafe fn list(h: HWND, msg: u32, i: usize, p: isize) {
    SendDlgItemMessageW(h, 15, msg, i, p);
}
unsafe fn add(h: HWND, u: &mut Ui, paths: Vec<PathBuf>) {
    let mut next = vec![];
    for p in paths {
        if !p.exists() || scan(&p, &mut next).is_err() {
            label(h, "Проверьте путь и права доступа к папке");
            return;
        }
    }
    let mut seen: std::collections::HashSet<_> = u
        .files
        .iter()
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect();
    next.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
    if next.is_empty() {
        label(h, "Новых DXF не найдено");
        return;
    }
    for p in next {
        list(
            h,
            LB_ADDSTRING,
            0,
            wide(&p.display().to_string()).as_ptr() as _,
        );
        u.files.push(p)
    }
    style::path(h, false);
    style::refresh(h);
    label(h, "Готово к конвертации");
}
unsafe fn controls(h: HWND, on: bool) {
    for id in [1, 10, 11, 12, 13, 14, 19] {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(h, id), on as i32);
    }
}
unsafe extern "system" fn path_key(
    edit: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    if msg == WM_GETDLGCODE && (w == 13 || w == 27) {
        return 4;
    }
    if msg == WM_KEYDOWN && (w == 13 || w == 27) {
        let h = GetParent(edit);
        if w == 13 {
            PostMessageW(h, WM_COMMAND, 11, 0);
        } else {
            style::path(h, false);
            label(h, "Добавьте чертежи");
        }
        return 0;
    }
    if msg == WM_CHAR && (w == 13 || w == 27) {
        return 0;
    }
    if msg == WM_NCDESTROY {
        windows_sys::Win32::UI::Shell::RemoveWindowSubclass(edit, Some(path_key), id);
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(edit, msg, w, l)
}
unsafe extern "system" fn window(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Ui;
    if ptr.is_null() {
        return 0;
    }
    match msg {
        WM_GETMINMAXINFO => {
            let m = &mut *(l as *mut MINMAXINFO);
            m.ptMinTrackSize.x = 620;
            m.ptMinTrackSize.y = 580;
            return 1;
        }
        WM_MEASUREITEM => {
            (*(l as *mut MEASUREITEMSTRUCT)).itemHeight = 52;
            return 1;
        }
        WM_DRAWITEM => {
            style::item(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            style::paint(h);
            return 1;
        }
        WM_SIZE if w != 1 => {
            style::layout(h);
            return 1;
        }
        _ => (),
    }
    if msg == WM_CTLCOLORSTATIC
        || msg == WM_CTLCOLORDLG
        || msg == WM_CTLCOLORLISTBOX
        || msg == WM_CTLCOLOREDIT
    {
        let bg = if msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORLISTBOX {
            if msg == WM_CTLCOLOREDIT {
                0x1d1410
            } else {
                0x2b1f19
            }
        } else {
            0x1d1410
        };
        SetBkColor(w as _, bg);
        SetTextColor(
            w as _,
            if l == GetDlgItem(h, 20) as isize {
                0xc1e161
            } else {
                0xfbf6f3
            },
        );
        SetDCBrushColor(w as _, bg);
        return GetStockObject(DC_BRUSH) as isize;
    }
    if !matches!(
        msg,
        WM_INITDIALOG | WM_DROPFILES | WM_COMMAND | WM_TIMER | WM_CLOSE
    ) {
        return 0;
    }
    if msg == WM_COMMAND && w >> 16 != 0 {
        return 0;
    }
    let u = &mut *ptr;
    match msg {
        WM_INITDIALOG => {
            DragAcceptFiles(h, 1);
            windows_sys::Win32::UI::Shell::SetWindowSubclass(
                GetDlgItem(h, 10),
                Some(path_key),
                1,
                0,
            );
            let ico = LoadIconW(GetModuleHandleW(null()), 1 as _);
            SendMessageW(h, WM_SETICON, 1, ico as _);
            SendMessageW(h, WM_SETICON, 0, ico as _);
            u.font = CreateFontW(
                -15,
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
                wide("Segoe UI").as_ptr(),
            ) as _;
            SendDlgItemMessageW(h, 10, WM_SETFONT, u.font as _, 1);
            SendDlgItemMessageW(
                h,
                10,
                EM_SETCUEBANNER,
                1,
                wide("Вставьте путь к папке и нажмите Enter").as_ptr() as _,
            );
            SetWindowPos(h, null_mut(), 0, 0, 750, 640, SWP_NOMOVE | SWP_NOZORDER);
            style::path(h, false);
            style::refresh(h);
            list(h, LB_SETITEMHEIGHT, 0, 52);
            let paths = env::args_os()
                .skip(1)
                .map(PathBuf::from)
                .collect::<Vec<_>>();
            if !paths.is_empty() {
                add(h, u, paths)
            }
            return 1;
        }
        WM_CLOSE => {
            if u.rx.is_none() {
                EndDialog(h, 0);
            }
            return 1;
        }
        WM_DROPFILES => {
            let mut paths = vec![];
            for i in 0..DragQueryFileW(w as _, u32::MAX, null_mut(), 0) {
                let mut v = vec![0; DragQueryFileW(w as _, i, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(w as _, i, v.as_mut_ptr(), v.len() as u32);
                paths.push(PathBuf::from(std::ffi::OsString::from_wide(
                    &v[..n as usize],
                )));
            }
            DragFinish(w as _);
            if u.rx.is_none() {
                add(h, u, paths)
            }
        }
        WM_COMMAND if u.rx.is_none() => {
            let mut id = w & 65535;
            if id == 1
                && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == GetDlgItem(h, 10)
                && GetWindowTextLengthW(GetDlgItem(h, 10)) > 0
            {
                id = 11
            }
            match id {
                2 => {
                    EndDialog(h, 0);
                }
                11 => {
                    let mut buf = vec![0; 32768];
                    let n = GetDlgItemTextW(h, 10, buf.as_mut_ptr(), 32768);
                    let s = String::from_utf16_lossy(&buf[..n as usize]);
                    let p = PathBuf::from(s.trim().trim_matches('"'));
                    if p.exists() {
                        SetDlgItemTextW(h, 10, wide("").as_ptr());
                    }
                    add(h, u, vec![p]);
                }
                12 => {
                    let mut buf = vec![0u16; 65536];
                    let mut o: OPENFILENAMEW = std::mem::zeroed();
                    let filter = wide("DXF\0*.dxf\0");
                    o.lStructSize = std::mem::size_of_val(&o) as _;
                    o.hwndOwner = h;
                    o.lpstrFilter = filter.as_ptr();
                    o.lpstrFile = buf.as_mut_ptr();
                    o.nMaxFile = 65536;
                    o.Flags =
                        OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
                    if GetOpenFileNameW(&mut o) != 0 {
                        let mut paths = buf
                            .split(|x| *x == 0)
                            .take_while(|a| !a.is_empty())
                            .map(|a| PathBuf::from(std::ffi::OsString::from_wide(a)))
                            .collect::<Vec<_>>();
                        if paths.len() > 1 {
                            let dir = paths.remove(0);
                            for p in &mut paths {
                                *p = dir.join(&p)
                            }
                        }
                        add(h, u, paths)
                    }
                }
                13 => {
                    style::path(h, true);
                    label(h, "Вставьте путь к папке и нажмите Enter");
                }
                19 => {
                    if let Some(p) = pick() {
                        add(h, u, vec![p])
                    }
                }
                14 => {
                    u.files.clear();
                    list(h, LB_RESETCONTENT, 0, 0);
                    style::refresh(h);
                    label(h, "Добавьте чертежи");
                }
                1 => {
                    if u.files.is_empty() {
                        label(h, "Сначала добавьте папку или файлы");
                        return 1;
                    }
                    let count = u
                        .files
                        .iter()
                        .filter(|p| p.with_extension("pdf").exists())
                        .count();
                    if count > 0
                        && dialog(&format!("Заменить существующие PDF ({count})?"), 0x124) != 6
                    {
                        return 1;
                    }
                    let (tx, rx) = mpsc::channel();
                    u.rx = Some(rx);
                    u.done = 0;
                    u.bad = 0;
                    style::path(h, false);
                    controls(h, false);
                    label(h, "Конвертация…");

                    let files = u.files.clone();
                    thread::spawn(move || process(&files, tx));
                    SetTimer(h, 1, 30, None);
                }
                _ => return 0,
            }
        }
        WM_TIMER => {
            if let Some(rx) = &u.rx {
                for (i, r) in rx.try_iter().take(200) {
                    u.done += 1;
                    let status = match r {
                        Ok(_) => "Готово".to_string(),
                        Err(e) => {
                            u.bad += 1;
                            e
                        }
                    };
                    list(h, LB_DELETESTRING, i, 0);
                    list(
                        h,
                        LB_INSERTSTRING,
                        i,
                        wide(&format!("{status}   •   {}", u.files[i].display())).as_ptr() as _,
                    );
                }
                let n = u.files.len();
                let pct = u.done * 100 / n;

                label(
                    h,
                    &format!(
                        "{pct}%     Обработано: {} из {n}     Создано: {}     Ошибок: {}",
                        u.done,
                        u.done - u.bad,
                        u.bad
                    ),
                );
                if u.done == n {
                    KillTimer(h, 1);
                    u.rx = None;
                    controls(h, true);
                }
            }
        }
        _ => return 0,
    }
    1
}
fn main() {
    let mut args = env::args_os().skip(1);
    if args.next().is_some_and(|s| s == "--batch") {
        let mut files = vec![];
        for p in args {
            if scan(Path::new(&p), &mut files).is_err() {
                std::process::exit(2)
            }
        }
        let (tx, rx) = mpsc::channel();
        process(&files, tx);
        if files.is_empty() || rx.into_iter().any(|(_, r)| r.is_err()) {
            std::process::exit(1)
        }
        return;
    }
    unsafe {
        InitCommonControls();
        let mut ui = Box::<Ui>::default();
        let rc = DialogBoxParamW(
            GetModuleHandleW(null()),
            101 as _,
            null_mut(),
            Some(window),
            (&mut *ui) as *mut Ui as _,
        );
        if rc < 0 {
            dialog("Ошибка открытия окна", 16);
        }
        DeleteObject(ui.font as _);
    }
}
