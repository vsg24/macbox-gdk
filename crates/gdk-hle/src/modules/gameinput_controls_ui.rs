//! Native controls editor, opened from the game with F10.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging as w;
use windows_sys::core::{PCWSTR, w};

use super::controls;

const EDIT: usize = 100;
const CLASSIC: usize = 101;
const MODERN: usize = 102;
const SAVE: usize = 103;
const IMPORT: usize = 104;
const EXPORT: usize = 105;
const STATUS: usize = 106;
const OPENING: usize = 1;
static WINDOW: AtomicUsize = AtomicUsize::new(0);

pub(super) fn is_open() -> bool {
    WINDOW.load(Ordering::Acquire) != 0
}

pub(super) fn toggle(owner: HWND) {
    let owner = owner as usize;
    match WINDOW.compare_exchange(0, OPENING, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => {
            if let Err(error) =
                std::thread::Builder::new()
                    .name("controls".into())
                    .spawn(move || {
                        run(owner as HWND);
                        WINDOW.store(0, Ordering::Release);
                    })
            {
                WINDOW.store(0, Ordering::Release);
                tracing::warn!(%error, "could not open controls");
            }
        }
        // SAFETY: this asks the editor's message thread to close its window.
        Err(window) if window != OPENING => unsafe {
            w::PostMessageW(window as HWND, w::WM_CLOSE, 0, 0);
        },
        Err(_) => {}
    }
}

fn run(owner: HWND) {
    // SAFETY: the module is this executable; the class and its callback live for the process.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w::WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: w!("MacBoxControls"),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            hCursor: w::LoadCursorW(null_mut(), w::IDC_ARROW),
            ..w::WNDCLASSW::default()
        };
        w::RegisterClassW(&class);
        let hwnd = w::CreateWindowExW(
            w::WS_EX_DLGMODALFRAME,
            class.lpszClassName,
            w!("MacBox Controls"),
            w::WS_CAPTION | w::WS_SYSMENU,
            w::CW_USEDEFAULT,
            w::CW_USEDEFAULT,
            645,
            610,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            tracing::warn!("could not create controls window");
            return;
        }
        WINDOW.store(hwnd as usize, Ordering::Release);
        w::ShowWindow(hwnd, w::SW_SHOW);
        w::SetForegroundWindow(hwnd);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(w::GetDlgItem(hwnd, EDIT as i32));

        let mut message = w::MSG::default();
        while w::GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if matches!(message.message, w::WM_KEYDOWN | w::WM_SYSKEYDOWN)
                && matches!(message.wParam, 0x1b | 0x79)
                && message.lParam & (1 << 30) == 0
            {
                w::DestroyWindow(hwnd);
                break;
            }
            if w::IsDialogMessageW(hwnd, &message) == 0 {
                w::TranslateMessage(&message);
                w::DispatchMessageW(&message);
            }
        }
    }
}

extern "system" fn proc(hwnd: HWND, message: u32, param: WPARAM, data: LPARAM) -> LRESULT {
    match message {
        w::WM_CREATE => init(hwnd),
        w::WM_COMMAND if matches!(param & 0xffff, CLASSIC | MODERN | SAVE | IMPORT | EXPORT) => {
            if let Err(error) = command(hwnd, param & 0xffff) {
                set_text(child(hwnd, STATUS), &error);
            }
        }
        w::WM_DESTROY => unsafe { w::PostQuitMessage(0) },
        // SAFETY: the default procedure handles this window's other messages.
        _ => return unsafe { w::DefWindowProcW(hwnd, message, param, data) },
    }
    0
}

fn child(hwnd: HWND, id: usize) -> HWND {
    // SAFETY: this queries a child of the editor window.
    unsafe { w::GetDlgItem(hwnd, id as i32) }
}

fn init(hwnd: HWND) {
    let add = |class: PCWSTR, text: PCWSTR, style, rect: [i32; 4], id| {
        // SAFETY: built-in child classes and fixed rectangles inside the editor.
        unsafe {
            let item = w::CreateWindowExW(
                if id == EDIT { w::WS_EX_CLIENTEDGE } else { 0 },
                class,
                text,
                w::WS_CHILD | w::WS_VISIBLE | style,
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                hwnd,
                id as _,
                GetModuleHandleW(null()),
                null(),
            );
            w::SendMessageW(
                item,
                w::WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as usize,
                1,
            );
            item
        }
    };
    add(
        w!("STATIC"),
        w!("Edit bindings and mouse options, then choose Save. F10 or Esc closes this window."),
        0,
        [16, 16, 590, 23],
        0,
    );
    add(
        w!("BUTTON"),
        w!("Classic PC"),
        w::WS_TABSTOP,
        [16, 46, 105, 30],
        CLASSIC,
    );
    add(
        w!("BUTTON"),
        w!("Modern PC"),
        w::WS_TABSTOP,
        [130, 46, 105, 30],
        MODERN,
    );
    let edit = add(
        w!("EDIT"),
        w!(""),
        w::WS_TABSTOP | w::WS_VSCROLL | w::ES_MULTILINE as u32 | w::ES_AUTOVSCROLL as u32,
        [16, 90, 594, 390],
        EDIT,
    );
    add(
        w!("BUTTON"),
        w!("Save"),
        w::WS_TABSTOP,
        [16, 494, 90, 30],
        SAVE,
    );
    add(
        w!("BUTTON"),
        w!("Import…"),
        w::WS_TABSTOP,
        [117, 494, 90, 30],
        IMPORT,
    );
    add(
        w!("BUTTON"),
        w!("Export…"),
        w::WS_TABSTOP,
        [218, 494, 90, 30],
        EXPORT,
    );
    add(w!("STATIC"), w!(""), 0, [16, 532, 594, 22], STATUS);
    let text = controls::file_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(|| controls::template("classic", ""));
    set_text(edit, &text);
}

fn text(hwnd: HWND) -> String {
    // SAFETY: GetWindowText writes at most the allocated number of UTF-16 units.
    unsafe {
        let size = w::GetWindowTextLengthW(hwnd);
        let mut chars = vec![0; size as usize + 1];
        let count = w::GetWindowTextW(hwnd, chars.as_mut_ptr(), size + 1);
        String::from_utf16_lossy(&chars[..count as usize]).replace("\r\n", "\n")
    }
}

fn set_text(hwnd: HWND, text: &str) {
    let text: Vec<_> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: a NUL-terminated buffer valid for the duration of this call.
    unsafe {
        w::SetWindowTextW(hwnd, text.as_ptr());
    }
}

fn command(hwnd: HWND, id: usize) -> Result<(), String> {
    let edit = child(hwnd, EDIT);
    let status = child(hwnd, STATUS);
    let text = text(edit);
    match id {
        CLASSIC | MODERN => {
            let profile = if id == CLASSIC { "classic" } else { "modern" };
            set_text(edit, &controls::template(profile, &text));
            set_text(status, "Preset selected. Choose Save to apply it.");
        }
        SAVE => {
            apply(edit, status, &text, "Controls saved and applied.")?;
        }
        IMPORT => {
            if let Some(path) = choose_file(hwnd, false)? {
                let imported = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
                let shared = controls::shareable(&imported);
                if shared.is_empty() {
                    return Err("The selected file contains no controls.".into());
                }
                apply(edit, status, &shared, "Controls imported and applied.")?;
            }
        }
        EXPORT => {
            if let Some(path) = choose_file(hwnd, true)? {
                let exported = format!(
                    "[macbox-settings]\nformat = macbox-controls\nversion = 1\n\n[controls]\n{}\n",
                    controls::shareable(&text)
                );
                save(&path, &exported).map_err(|error| error.to_string())?;
                set_text(status, "Controls exported.");
            }
        }
        _ => {}
    }
    Ok(())
}

fn apply(editor: HWND, status: HWND, text: &str, message: &str) -> Result<(), String> {
    let config = controls::file_path().ok_or("MACBOX_CONTROLS_FILE is unset.")?;
    let text = controls::normalize_profile(text);
    save(&config, &text).map_err(|error| error.to_string())?;
    controls::load_text(&text);
    set_text(editor, &text);
    set_text(status, message);
    Ok(())
}

fn choose_file(owner: HWND, export: bool) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetSaveFileNameW, OFN_OVERWRITEPROMPT,
    };

    let mut buffer = [0u16; 4096];
    if export {
        for (out, ch) in buffer.iter_mut().zip("macbox-controls.ini".encode_utf16()) {
            *out = ch;
        }
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Controls files\0*.ini\0All files\0*.*\0"),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrDefExt: w!("ini"),
        Flags: OFN_NOCHANGEDIR
            | if export {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..OPENFILENAMEW::default()
    };
    // SAFETY: the structure and all its buffers outlive the modal dialog.
    let ok = unsafe {
        if export {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if ok == 0 {
        // SAFETY: probes the error from the dialog on this thread.
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(None)
        } else {
            Err(format!("File dialog error {error:#x}."))
        };
    }
    let end = buffer
        .iter()
        .position(|&ch| ch == 0)
        .unwrap_or(buffer.len());
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..end]).into()))
}

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder)?;
    }
    let file = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&file)?;
    let result = out.write_all(text.as_bytes());
    drop(out);
    let result = result.and_then(|()| std::fs::rename(&file, path));
    if result.is_err() {
        let _ = std::fs::remove_file(file);
    }
    result
}
