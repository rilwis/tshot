//! Những thứ std và CRT thường lo.
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use windows_sys::Win32::System::Threading::ExitProcess;

#[no_mangle]
extern "system" fn start() -> ! {
    unsafe {
        crate::app::run();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

struct Heap;

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { malloc(layout.size()) as *mut u8 } // luôn căn 16 byte
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) { free(p as *mut c_void) }
    unsafe fn realloc(&self, p: *mut u8, _: Layout, size: usize) -> *mut u8 { realloc(p as *mut c_void, size) as *mut u8 }
}

#[global_allocator]
static HEAP: Heap = Heap;

// Trình biên dịch và libwebp gọi tới các hàm này. ucrtbase và ntdll luôn có sẵn từ Windows 10.
#[allow(dead_code)]
#[link(name = "ucrtbase", kind = "raw-dylib")]
extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn calloc(n: usize, size: usize) -> *mut c_void;
    fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn qsort(p: *mut c_void, n: usize, size: usize, compare: *const c_void);
    fn abs(v: i32) -> i32;
    fn sqrt(v: f64) -> f64;
    fn pow(a: f64, b: f64) -> f64;
    fn log(v: f64) -> f64;
    fn log10(v: f64) -> f64;
    fn floor(v: f64) -> f64;
    fn ceil(v: f64) -> f64;
    fn expf(v: f32) -> f32;
    fn logf(v: f32) -> f32;
    fn powf(a: f32, b: f32) -> f32;
    fn sqrtf(v: f32) -> f32;
    fn fminf(a: f32, b: f32) -> f32;
    fn fmaxf(a: f32, b: f32) -> f32;
}

#[allow(dead_code)]
#[link(name = "ntdll", kind = "raw-dylib")]
extern "C" {
    fn memcpy(to: *mut u8, from: *const u8, n: usize) -> *mut u8;
    fn memmove(to: *mut u8, from: *const u8, n: usize) -> *mut u8;
    fn memset(to: *mut u8, value: i32, n: usize) -> *mut u8;
    fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32;
    fn __chkstk();
}

/// Trình biên dịch C đòi ký hiệu này khi có số thực.
#[no_mangle]
static _fltused: i32 = 0;

/// `core` dịch sẵn có nhắc tới hàm này dù đã đặt panic = "abort".
#[no_mangle]
extern "C" fn __CxxFrameHandler3() {}
