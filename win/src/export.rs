//! Đưa ảnh vào clipboard và lưu ra file.
use crate::draw::GdiPlus;
use crate::image::{dib, push, push_number};
use crate::upload;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, transmute, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT, CLIPBOARD_FORMAT};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::SHCreateDirectoryExW;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Ảnh cuối cùng: vùng chọn và ghi chú, BGRX.
pub struct Image {
    pub pixels: Vec<u32>,
    pub w: i32,
    pub scale: f32,
}

impl Image {
    fn h(&self) -> i32 { (self.pixels.len() / self.w as usize) as i32 }
}

pub unsafe fn copy(image: &Image, owner: HWND) -> bool {
    put(CF_DIB, &dib(&image.pixels, image.w), owner)
}

/// `text` có số 0 ở cuối.
pub unsafe fn copy_text(text: &[u16], owner: HWND) -> bool {
    put(CF_UNICODETEXT, core::slice::from_raw_parts(text.as_ptr() as *const u8, text.len() * 2), owner)
}

unsafe fn put(format: CLIPBOARD_FORMAT, data: &[u8], owner: HWND) -> bool {
    let memory = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if memory.is_null() { return false }
    let to = GlobalLock(memory) as *mut u8;
    if !to.is_null() {
        to.copy_from_nonoverlapping(data.as_ptr(), data.len());
        GlobalUnlock(memory);
        // App khác có thể đang giữ clipboard trong chốc lát.
        for _ in 0..20 {
            if OpenClipboard(owner) != 0 {
                EmptyClipboard();
                let ok = !SetClipboardData(format as u32, memory).is_null();
                CloseClipboard();
                if ok { return true } // bộ nhớ giờ thuộc về Windows
                break;
            }
            Sleep(10);
        }
    }
    GlobalFree(memory);
    false
}

// MARK: Lưu và upload

pub struct Job {
    pub image: Image,
    pub folder: Vec<u16>, // không có số 0 ở cuối
    pub window: HWND,
    pub message: u32,
    /// Gửi lên địa chỉ này thay vì lưu file.
    pub server: Option<Vec<u16>>,
    /// Đường dẫn hoặc link, có số 0 ở cuối, và cỡ file. Nếu lỗi thì là lý do, để trống nếu không rõ.
    pub result: Result<(Vec<u16>, u32), Vec<u16>>,
    name: Vec<u16>,
}

/// Nén rồi ghi file hoặc upload ở luồng khác. Xong thì gửi `message` tới `window`, LPARAM là `Box<Job>`. Trả về handle của luồng.
pub unsafe fn save(image: Image, folder: Vec<u16>, server: Option<Vec<u16>>, window: HWND, message: u32) -> HANDLE {
    let job = Box::new(Job { image, folder, window, message, server, result: Err(Vec::new()), name: file_name() });
    CreateThread(null(), 0, Some(work), Box::into_raw(job) as *const c_void, 0, null_mut())
}

unsafe extern "system" fn work(job: *mut c_void) -> u32 {
    let mut job = Box::from_raw(job as *mut Job);
    if let Some((data, ext)) = smallest(&job.image) {
        job.result = match &job.server {
            None => write(&job, &data, ext).ok_or(Vec::new()),
            Some(server) => upload::send(&data, ext, server).map(|mut link| {
                link.push(0);
                (link, data.len() as u32)
            }),
        };
    }
    let (window, message) = (job.window, job.message);
    PostMessageW(window, message, 0, Box::into_raw(job) as LPARAM);
    0
}

/// "2026-12-23 at 20.45.10"
unsafe fn file_name() -> Vec<u16> {
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let mut name = Vec::new();
    for (value, digits, tail) in [(t.wYear, 4, "-"), (t.wMonth, 2, "-"), (t.wDay, 2, " at "), (t.wHour, 2, "."), (t.wMinute, 2, "."), (t.wSecond, 2, "")] {
        push_number(&mut name, value as u32, digits);
        push(&mut name, tail);
    }
    name
}

unsafe fn write(job: &Job, data: &[u8], ext: &str) -> Option<(Vec<u16>, u32)> {
    let mut folder = job.folder.clone();
    folder.push(0);
    SHCreateDirectoryExW(null_mut(), folder.as_ptr(), null());
    for n in 1..1000 {
        let mut path = job.folder.clone();
        push(&mut path, "\\");
        path.extend_from_slice(&job.name);
        if n > 1 {
            push(&mut path, " (");
            push_number(&mut path, n, 1);
            push(&mut path, ")");
        }
        push(&mut path, ext);
        path.push(0);
        let file = CreateFileW(path.as_ptr(), GENERIC_WRITE, 0, null(), CREATE_NEW, FILE_ATTRIBUTE_NORMAL, null_mut());
        if file == INVALID_HANDLE_VALUE {
            if GetLastError() == ERROR_FILE_EXISTS { continue }
            return None;
        }
        let mut written = 0;
        let ok = WriteFile(file, data.as_ptr(), data.len() as u32, &mut written, null_mut()) != 0 && written as usize == data.len();
        CloseHandle(file);
        if ok { return Some((path, written)) }
        DeleteFileW(path.as_ptr());
        return None;
    }
    None
}

struct Task {
    image: *const Image,
    encode: unsafe fn(&Image) -> Vec<u8>,
    out: Vec<u8>,
}

/// Nén song song mọi định dạng rồi giữ bản nhỏ nhất.
unsafe fn smallest(image: &Image) -> Option<(Vec<u8>, &'static str)> {
    let _gdi = GdiPlus::start();
    let formats: [(unsafe fn(&Image) -> Vec<u8>, &str); 4] =
        [(png, ".png"), (jpeg, ".jpg"), (|i| webp(i, false), ".webp"), (|i| webp(i, true), ".webp")];
    let mut tasks = formats.map(|(encode, _)| Task { image, encode, out: Vec::new() });
    let mut threads = [null_mut(); 4];
    for (task, thread) in tasks.iter_mut().zip(&mut threads) {
        let task = task as *mut Task as *mut c_void;
        *thread = CreateThread(null(), 0, Some(run), task, 0, null_mut());
        if thread.is_null() { run(task); }
    }
    for thread in threads.into_iter().filter(|t| !t.is_null()) {
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
    }
    let best = tasks.into_iter().zip(formats).filter(|(task, _)| !task.out.is_empty()).min_by_key(|(task, _)| task.out.len());
    best.map(|(task, (_, ext))| (task.out, ext))
}

unsafe extern "system" fn run(task: *mut c_void) -> u32 {
    let task = &mut *(task as *mut Task);
    task.out = (task.encode)(&*task.image);
    0
}

const fn codec(id: u32) -> GUID {
    GUID { data1: id, data2: 0x1A04, data3: 0x11D3, data4: [0x9A, 0x73, 0, 0, 0xF8, 0x1E, 0xF3, 0x2E] }
}

unsafe fn png(image: &Image) -> Vec<u8> {
    encode(image, codec(0x557CF406), null())
}

unsafe fn jpeg(image: &Image) -> Vec<u8> {
    let mut quality = 85u32;
    let parameters = EncoderParameters {
        Count: 1,
        Parameter: [EncoderParameter {
            Guid: GUID { data1: 0x1D5BE4B5, data2: 0xFA4A, data3: 0x452D, data4: [0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB] },
            NumberOfValues: 1,
            Type: EncoderParameterValueTypeLong as u32,
            Value: &mut quality as *mut u32 as *mut c_void,
        }],
    };
    encode(image, codec(0x557CF401), &parameters)
}

unsafe fn encode(image: &Image, codec: GUID, parameters: *const EncoderParameters) -> Vec<u8> {
    const RGB24: i32 = 0x21808;
    let mut out = Vec::new();
    let data = dib(&image.pixels, image.w);
    let stride = (data.len() - 40) / image.h() as usize;
    let mut bitmap = null_mut();
    // DIB xếp hàng dưới trước nên bắt đầu từ hàng cuối và đi lùi.
    GdipCreateBitmapFromScan0(image.w, image.h(), -(stride as i32), RGB24, data.as_ptr().add(data.len() - stride), &mut bitmap);
    if bitmap.is_null() { return out }
    GdipBitmapSetResolution(bitmap, 96.0 * image.scale, 96.0 * image.scale);
    let mut stream: *mut c_void = null_mut();
    if CreateStreamOnHGlobal(null_mut(), 1, &mut stream) == 0 {
        // IStream: 2 = Release, 5 = Seek
        let table = *(stream as *const *const *const c_void);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = transmute(*table.add(2));
        let seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> i32 = transmute(*table.add(5));
        let (mut size, mut memory) = (0u64, null_mut());
        if GdipSaveImageToStream(bitmap as *mut GpImage, stream, &codec, parameters) == 0
            && seek(stream, 0, 2, &mut size) == 0 && GetHGlobalFromStream(stream, &mut memory) == 0 {
            let from = GlobalLock(memory) as *const u8;
            if !from.is_null() {
                out.extend_from_slice(core::slice::from_raw_parts(from, size as usize));
                GlobalUnlock(memory);
            }
        }
        release(stream);
    }
    GdipDisposeImage(bitmap as *mut GpImage);
    out
}

extern "C" {
    // Dùng chung với bản Mac: ../shared/webp.c
    fn tshot_webp(rgbx: *const u8, width: i32, height: i32, stride: i32, quality: f32, lossless: i32, out: *mut *mut u8) -> usize;
    fn tshot_webp_free(data: *mut u8);
}

unsafe fn webp(image: &Image, lossless: bool) -> Vec<u8> {
    let rgbx: Vec<u32> = image.pixels.iter().map(|p| p.swap_bytes() >> 8).collect();
    let mut data = null_mut();
    let size = tshot_webp(rgbx.as_ptr() as *const u8, image.w, image.h(), image.w * size_of::<u32>() as i32,
                          if lossless { 75.0 } else { 85.0 }, lossless as i32, &mut data);
    if size == 0 || data.is_null() { return Vec::new() }
    let out = core::slice::from_raw_parts(data, size).to_vec();
    tshot_webp_free(data);
    out
}
