//! Icon ở khay hệ thống, phím Print Screen, cài đặt và việc lưu file.
use crate::export::{self, Image, Job};
use crate::image::{push, push_bytes, push_number};
use crate::overlay;
use crate::update::{self, Found};
use crate::upload::SERVER;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::System::Threading::{CreateMutexW, CreateThread, GetCurrentThreadId, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TRAY: u32 = WM_APP;
const SAVED: u32 = WM_APP + 1;
const CHECKED: u32 = WM_APP + 2;
const CAPTURE: usize = 1;
const FOLDER: usize = 2;
const QUIT: usize = 3;
const ABOUT: usize = 4;
const UPDATE: usize = 5;
// Timer; các số nhỏ hơn dành cho việc đăng ký lại phím Print Screen.
const CHECK: usize = 100;
const INSTALL: usize = 101;
const KEY: PCWSTR = w!("Software\\TShot");
const KEYBOARD: PCWSTR = w!("Control Panel\\Keyboard");
const SNIPPING: PCWSTR = w!("PrintScreenKeyForSnippingEnabled");
/// Windows chưa ghi giá trị nào: nghĩa là bật trên Windows 11, tắt trên Windows 10.
const UNSET: u32 = 2;

/// Chỉ dùng ở luồng chính.
struct Global<T>(Cell<T>);
unsafe impl<T> Sync for Global<T> {}
static WINDOW: Global<HWND> = Global(Cell::new(null_mut()));
static TASKBAR_CREATED: Global<u32> = Global(Cell::new(0));
/// Các luồng đang ghi file, để chờ trước khi thoát.
static SAVING: Global<Vec<HANDLE>> = Global(Cell::new(Vec::new()));
/// File vừa lưu hoặc link vừa upload, để mở khi bấm vào thông báo.
static LAST: Global<Vec<u16>> = Global(Cell::new(Vec::new()));
/// Lần cuối hỏi được GitHub, tính bằng mili giây từ lúc mở máy, kể cả lúc ngủ.
static LAST_CHECK: Global<Option<u64>> = Global(Cell::new(None));
/// Bản mới mà app không tự cài được.
static AVAILABLE: Global<Vec<u16>> = Global(Cell::new(Vec::new()));
static RESTART: Global<bool> = Global(Cell::new(false));

pub unsafe fn run() {
    let mutex = CreateMutexW(null(), 0, w!("TShot.SingleInstance"));
    if GetLastError() == ERROR_ALREADY_EXISTS { return }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    register(w!("TShot"), Some(proc), null_mut(), 0);
    overlay::register();
    let window = CreateWindowExW(0, w!("TShot"), w!("TShot"), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance(), null());
    WINDOW.0.set(window);
    TASKBAR_CREATED.0.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    tray(NIM_ADD);
    SetTimer(window, CHECK, 3_600_000, None);
    check();
    if take_print_screen() { SetTimer(window, 6, 500, None); }
    if !hotkey(window) {
        alert(w!("Another app is using the Print Screen key. Turn off that key in the other app, then reopen TShot.\n\nYou can still capture from the TShot icon in the taskbar."));
    }

    let mut message: MSG = zeroed();
    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
        if overlay::filter(&message) { continue }
        TranslateMessage(&message);
        DispatchMessageW(&message);
        overlay::after(&message);
    }
    tray(NIM_DELETE);
    give_print_screen();
    for thread in SAVING.0.take() { WaitForSingleObject(thread, INFINITE); }
    if RESTART.0.get() {
        CloseHandle(mutex); // để bản mới không tưởng là app đang chạy
        ShellExecuteW(null_mut(), null(), update::exe("").as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

pub unsafe fn instance() -> HINSTANCE {
    GetModuleHandleW(null())
}

pub unsafe fn register(name: PCWSTR, proc: WNDPROC, cursor: HCURSOR, style: WNDCLASS_STYLES) {
    let mut class: WNDCLASSW = zeroed();
    class.style = style;
    class.lpfnWndProc = proc;
    class.hInstance = instance();
    class.hCursor = cursor;
    class.lpszClassName = name;
    RegisterClassW(&class);
}

pub unsafe fn alert(text: PCWSTR) {
    MessageBoxW(null_mut(), text, w!("TShot"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
}

unsafe extern "system" fn proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_HOTKEY => capture(),
        WM_COMMAND => match wp & 0xFFFF {
            CAPTURE => capture(),
            FOLDER => choose_folder(),
            // Luồng riêng, vì vòng lặp message của hộp thoại không chuyển phím cho lớp phủ khi đang chụp.
            ABOUT => { CloseHandle(CreateThread(null(), 0, Some(about), null(), 0, null_mut())); }
            UPDATE => { ShellExecuteW(null_mut(), null(), w!("https://github.com/rilwis/tshot/releases/latest"), null(), null(), SW_SHOWNORMAL); }
            // Chờ ảnh đang ghi hoặc gửi. Tin báo kết quả đã nằm trước WM_CLOSE nên link vẫn kịp vào clipboard.
            QUIT => {
                for thread in SAVING.0.take() { WaitForSingleObject(thread, INFINITE); }
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
            _ => {}
        },
        TRAY => match lp as u32 {
            WM_LBUTTONUP => capture(),
            WM_RBUTTONUP => menu(window),
            NIN_BALLOONUSERCLICK => reveal(),
            _ => {}
        },
        WM_TIMER if wp == CHECK => check(),
        WM_TIMER if wp == INSTALL => install(window),
        CHECKED => checked(window, *Box::from_raw(lp as *mut Found)),
        // Explorer nhả phím sau một lúc; đăng ký trước lúc đó thì không có tác dụng, nên đăng ký lại vài lần.
        WM_TIMER => {
            KillTimer(window, wp);
            hotkey(window);
            if wp > 1 { SetTimer(window, wp - 1, 500, None); }
        }
        SAVED => saved(*Box::from_raw(lp as *mut Job)),
        WM_DESTROY => PostQuitMessage(0),
        // Tắt máy hay đăng xuất thì vòng lặp message không kịp kết thúc.
        WM_ENDSESSION if wp != 0 => give_print_screen(),
        // Explorer khởi động lại thì khay mất icon.
        _ if message == TASKBAR_CREATED.0.get() && message != 0 => tray(NIM_ADD),
        _ => return DefWindowProcW(window, message, wp, lp),
    }
    0
}

unsafe fn capture() {
    overlay::begin(read(KEY, w!("tool")).unwrap_or(1) as usize, read(KEY, w!("size")).unwrap_or(1) as usize);
}

// MARK: Phím Print Screen

/// Khi Windows 11 dùng Print Screen để mở Snipping Tool, RegisterHotKey vẫn báo thành công nhưng phím không tới app.
/// Tắt tùy chọn đó trong lúc chạy. Giá trị cũ lưu trong registry nên lần chạy sau vẫn trả lại đúng nếu app bị crash.
unsafe fn take_print_screen() -> bool {
    let old = read(KEYBOARD, SNIPPING).unwrap_or(UNSET);
    if old == 0 { return false }
    write(KEY, w!("snipping"), old);
    write(KEYBOARD, SNIPPING, 0);
    true
}

unsafe fn hotkey(window: HWND) -> bool {
    UnregisterHotKey(window, CAPTURE as i32);
    RegisterHotKey(window, CAPTURE as i32, MOD_NOREPEAT, VK_SNAPSHOT as u32) != 0
}

unsafe fn give_print_screen() {
    let Some(old) = read(KEY, w!("snipping")) else { return };
    if old == UNSET { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEYBOARD, SNIPPING); } else { write(KEYBOARD, SNIPPING, old) }
    RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, w!("snipping"));
}

// MARK: Khay hệ thống

unsafe fn tray_data() -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = zeroed();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = WINDOW.0.get();
    data
}

fn fill(to: &mut [u16], text: &[u16]) {
    let n = text.len().min(to.len() - 1);
    to[..n].copy_from_slice(&text[..n]);
}

unsafe fn tray(action: NOTIFY_ICON_MESSAGE) {
    let mut data = tray_data();
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY;
    if action == NIM_ADD {
        data.hIcon = LoadImageW(instance(), 1 as PCWSTR, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), 0) as HICON; // icon.res
        let mut tip = Vec::new();
        push(&mut tip, "TShot (Print Screen)");
        fill(&mut data.szTip, &tip);
    }
    Shell_NotifyIconW(action, &data);
}

unsafe fn menu(window: HWND) {
    let mut folder = Vec::new();
    push(&mut folder, "Save to: ");
    folder.extend_from_slice(&save_folder());
    push(&mut folder, "…\0");

    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, CAPTURE, w!("Capture Area\tPrint Screen"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, FOLDER, folder.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let available = AVAILABLE.0.take();
    if !available.is_empty() {
        let mut title = Vec::new();
        push(&mut title, "Download TShot ");
        title.extend_from_slice(&available);
        title.push(0);
        AppendMenuW(menu, MF_STRING, UPDATE, title.as_ptr());
    }
    AVAILABLE.0.set(available);
    AppendMenuW(menu, MF_STRING, ABOUT, w!("About TShot"));
    AppendMenuW(menu, MF_STRING, QUIT, w!("Quit TShot"));
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(window); // thiếu dòng này thì bấm ra ngoài menu không đóng
    TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, 0, window, null());
    DestroyMenu(menu);
}

unsafe extern "system" fn about(_: *mut c_void) -> u32 {
    let title = w!("About TShot");
    let open = FindWindowW(w!("#32770"), title);
    if !open.is_null() {
        SetForegroundWindow(open);
        return 0;
    }
    let mut now: SYSTEMTIME = zeroed();
    GetLocalTime(&mut now);
    let mut text = Vec::new();
    push(&mut text, "Copyright © ");
    push_number(&mut text, now.wYear as u32, 4);
    push(&mut text, " Tran Ngoc Tuan Anh\n<a>rilwis.com</a>\0");
    // Giấy phép BSD yêu cầu kèm theo bản phân phối.
    let mut license = Vec::new();
    push(&mut license, concat!("TShot uses libwebp.\n\n", include_str!("../vendor/libwebp/COPYING"), "\0"));
    let mut version = Vec::new();
    push(&mut version, concat!("TShot ", env!("APP_VERSION"), "\0"));
    let mut dialog: TASKDIALOGCONFIG = zeroed();
    dialog.cbSize = size_of::<TASKDIALOGCONFIG>() as u32;
    dialog.hInstance = instance();
    dialog.dwFlags = TDF_ENABLE_HYPERLINKS | TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    dialog.dwCommonButtons = TDCBF_OK_BUTTON;
    dialog.pszWindowTitle = title;
    dialog.Anonymous1.pszMainIcon = 1 as PCWSTR; // icon.res
    dialog.pszMainInstruction = version.as_ptr();
    dialog.pszContent = text.as_ptr();
    dialog.pszExpandedInformation = license.as_ptr();
    dialog.pszExpandedControlText = w!("Hide licenses");
    dialog.pszCollapsedControlText = w!("Show licenses");
    dialog.pfCallback = Some(about_event);
    TaskDialogIndirect(&dialog, null_mut(), null_mut(), null_mut());
    0
}

unsafe extern "system" fn about_event(window: HWND, event: u32, _: WPARAM, _: LPARAM, _: isize) -> i32 {
    match event as i32 {
        TDN_CREATED => { SetForegroundWindow(window); }
        TDN_HYPERLINK_CLICKED => { ShellExecuteW(window, null(), w!("https://rilwis.com"), null(), null(), SW_SHOWNORMAL); }
        _ => {}
    }
    0
}

// MARK: Tự cập nhật

/// Mỗi giờ gọi một lần; hỏi được rồi thì nghỉ một ngày.
unsafe fn check() {
    if LAST_CHECK.0.get().is_some_and(|last| GetTickCount64() - last < 86_400_000) { return }
    let mut feed = trim(&read_text(w!("update"))); // chỉ để thử; bản mới vẫn phải có đúng chữ ký
    if feed.is_empty() { push(&mut feed, update::FEED) }
    CloseHandle(CreateThread(null(), 0, Some(check_work), Box::into_raw(Box::new(feed)) as *const c_void, 0, null_mut()));
}

unsafe extern "system" fn check_work(feed: *mut c_void) -> u32 {
    let found = Box::new(update::check(&Box::from_raw(feed as *mut Vec<u16>)));
    PostMessageW(WINDOW.0.get(), CHECKED, 0, Box::into_raw(found) as LPARAM);
    0
}

unsafe fn checked(window: HWND, found: Found) {
    if !matches!(found, Found::Unknown) { LAST_CHECK.0.set(Some(GetTickCount64())) }
    match found {
        Found::Ready => install(window),
        Found::Failed(version) => AVAILABLE.0.set(version),
        Found::Unknown | Found::Nothing => {}
    }
}

/// Thay file rồi mở lại, nhưng chờ tới khi không có lớp phủ, menu hay hộp thoại nào đang mở.
unsafe fn install(window: HWND) {
    let mut busy = false;
    EnumThreadWindows(GetCurrentThreadId(), Some(find_visible), &mut busy as *mut bool as LPARAM);
    if busy {
        SetTimer(window, INSTALL, 2000, None);
        return;
    }
    KillTimer(window, INSTALL);
    if !update::replace() { return }
    RESTART.0.set(true);
    PostMessageW(window, WM_COMMAND, QUIT, 0);
}

unsafe extern "system" fn find_visible(window: HWND, busy: LPARAM) -> i32 {
    if IsWindowVisible(window) == 0 { return 1 }
    *(busy as *mut bool) = true;
    0
}

// MARK: Cài đặt, ở HKEY_CURRENT_USER\Software\TShot

unsafe fn read(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let status = RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, null_mut(), &mut value as *mut u32 as *mut c_void, &mut size);
    (status == 0).then_some(value)
}

unsafe fn write(key: PCWSTR, name: PCWSTR, value: u32) {
    RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD, &value as *const u32 as *const c_void, 4);
}

/// Nhớ công cụ và cỡ nét cho lần chụp sau.
pub unsafe fn remember(tool: usize, size: usize) {
    write(KEY, w!("tool"), tool as u32);
    write(KEY, w!("size"), size as u32);
}

/// Trống nếu chưa đặt.
unsafe fn read_text(name: PCWSTR) -> [u16; MAX_PATH as usize] {
    let mut text = [0u16; MAX_PATH as usize];
    let mut size = size_of::<[u16; MAX_PATH as usize]>() as u32;
    let status = RegGetValueW(HKEY_CURRENT_USER, KEY, name, RRF_RT_REG_SZ, null_mut(), text.as_mut_ptr() as *mut c_void, &mut size);
    if status != 0 { text[0] = 0 }
    text
}

fn trim(text: &[u16]) -> Vec<u16> {
    text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())].to_vec()
}

/// Địa chỉ nhận ảnh; muốn dùng host riêng thì đặt giá trị "server".
unsafe fn server() -> Vec<u16> {
    let mut server = trim(&read_text(w!("server")));
    if server.is_empty() { push(&mut server, SERVER) }
    server
}

/// Không có số 0 ở cuối.
unsafe fn save_folder() -> Vec<u16> {
    let mut path = read_text(w!("folder"));
    if path[0] == 0 { SHGetFolderPathW(null_mut(), CSIDL_MYPICTURES as i32, null_mut(), 0, path.as_mut_ptr()); }
    trim(&path)
}

unsafe fn choose_folder() {
    OleInitialize(null());
    let mut info: BROWSEINFOW = zeroed();
    info.lpszTitle = w!("Save screenshots to:");
    info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let chosen = SHBrowseForFolderW(&info);
    if chosen.is_null() { return }
    let mut path = [0u16; MAX_PATH as usize];
    if SHGetPathFromIDListW(chosen, path.as_mut_ptr()) != 0 {
        let length = path.iter().position(|c| *c == 0).unwrap_or(0);
        RegSetKeyValueW(HKEY_CURRENT_USER, KEY, w!("folder"), REG_SZ, path.as_ptr() as *const c_void, (length as u32 + 1) * 2);
    }
    CoTaskMemFree(chosen as *const c_void);
}

// MARK: Lưu và upload

pub unsafe fn save(image: Image, upload: bool) {
    let thread = export::save(image, save_folder(), upload.then(|| server()), WINDOW.0.get(), SAVED);
    let mut saving = SAVING.0.take();
    saving.retain(|thread| {
        let done = WaitForSingleObject(*thread, 0) == WAIT_OBJECT_0;
        if done { CloseHandle(*thread); }
        !done
    });
    if !thread.is_null() { saving.push(thread) }
    SAVING.0.set(saving);
}

unsafe fn saved(job: Job) {
    let uploaded = job.server.is_some();
    let (path, bytes) = match job.result {
        Ok(result) => result,
        Err(reason) => {
            export::copy(&job.image, WINDOW.0.get());
            let mut text = Vec::new();
            push(&mut text, if uploaded { "Couldn't upload the image. " } else { "Couldn't save the file. " });
            text.extend_from_slice(&reason);
            push(&mut text, "\n\nThe image was copied to the clipboard so you don't lose it.\0");
            alert(text.as_ptr());
            return;
        }
    };
    let mut data = tray_data();
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_NOSOUND;
    let mut title = Vec::new();
    if uploaded {
        export::copy_text(&path, WINDOW.0.get());
        push(&mut title, "Link copied");
    } else {
        push(&mut title, "Saved · ");
        push_bytes(&mut title, bytes);
    }
    fill(&mut data.szInfoTitle, &title);
    let name = path.iter().rposition(|c| *c == b'\\' as u16).map_or(0, |i| i + 1); // link không có dấu này nên hiện cả
    fill(&mut data.szInfo, &path[name..]);
    Shell_NotifyIconW(NIM_MODIFY, &data);
    LAST.0.set(path);
}

/// Mở link, hoặc mở thư mục và chọn sẵn file vừa lưu.
unsafe fn reveal() {
    let path = LAST.0.take();
    if path.is_empty() { return }
    if path.starts_with(&server()) {
        ShellExecuteW(null_mut(), null(), path.as_ptr(), null(), null(), SW_SHOWNORMAL);
        LAST.0.set(path);
        return;
    }
    let mut arguments = Vec::new();
    push(&mut arguments, "/select,\"");
    arguments.extend_from_slice(&path[..path.len() - 1]);
    push(&mut arguments, "\"\0");
    ShellExecuteW(null_mut(), null(), w!("explorer.exe"), arguments.as_ptr(), null(), SW_SHOWNORMAL);
    LAST.0.set(path);
}
