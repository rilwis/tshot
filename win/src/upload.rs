//! Gửi ảnh tới server/index.php và nhận về link.
use crate::image::{push, push_number};
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Networking::WinHttp::*;

/// Đổi cùng lúc với server/index.php và mac/Sources/Upload.swift. Phải có dấu / ở cuối.
pub const SERVER: &str = "https://tshot.invalid/";

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { if !self.0.is_null() { WinHttpCloseHandle(self.0); } }
    }
}

fn text(s: &str) -> Vec<u16> {
    let mut out = Vec::new();
    push(&mut out, s);
    out
}

/// `server` không có số 0 ở cuối. Trả về link, hoặc lý do lỗi.
pub unsafe fn send(data: &[u8], ext: &str, server: &[u16]) -> Result<Vec<u16>, Vec<u16>> {
    let Some((status, answer)) = post(data, ext, server) else { return Err(text("The server can't be reached.")) };
    if status == 201 && answer.starts_with(server) { return Ok(answer) }
    // Script trả lời bằng một câu ngắn; trang lỗi của web server thì không đưa cho người dùng.
    if status >= 400 && !answer.is_empty() && answer.len() < 200 && !answer.contains(&(b'<' as u16)) { return Err(answer) }
    let mut reason = text("The server gave an unexpected answer (");
    push_number(&mut reason, status, 1);
    push(&mut reason, ").");
    Err(reason)
}

unsafe fn post(data: &[u8], ext: &str, server: &[u16]) -> Option<(u32, Vec<u16>)> {
    let mut url: URL_COMPONENTS = zeroed();
    url.dwStructSize = size_of::<URL_COMPONENTS>() as u32;
    url.dwHostNameLength = 1; // khác 0: xin con trỏ tới phần này trong `server`
    url.dwUrlPathLength = 1;
    if WinHttpCrackUrl(server.as_ptr(), server.len() as u32, 0, &mut url) == 0 { return None }
    let part = |start: *const u16, length: u32| {
        let mut part = core::slice::from_raw_parts(start, length as usize).to_vec();
        part.push(0);
        part
    };
    let (host, path) = (part(url.lpszHostName, url.dwHostNameLength), part(url.lpszUrlPath, url.dwUrlPathLength));
    let secure = if url.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { 0 };

    let session = Handle(WinHttpOpen(w!("TShot"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
    WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
    let connection = Handle(WinHttpConnect(session.0, host.as_ptr(), url.nPort, 0));
    let request = Handle(WinHttpOpenRequest(connection.0, w!("POST"), path.as_ptr(), null(), null(), null(), secure));
    let mut header = text("Content-Type: image/");
    push(&mut header, &ext[1..]);
    let size = data.len() as u32;
    if WinHttpSendRequest(request.0, header.as_ptr(), header.len() as u32, data.as_ptr() as *const c_void, size, size, 0) == 0
        || WinHttpReceiveResponse(request.0, null_mut()) == 0 { return None }

    let (mut status, mut length) = (0u32, 4u32);
    WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as *mut c_void, &mut length, null_mut());
    let mut answer = Vec::new();
    let mut buffer = [0u8; 512];
    while answer.len() < 4096 {
        let mut n = 0;
        if WinHttpReadData(request.0, buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32, &mut n) == 0 { return None }
        if n == 0 { break }
        answer.extend(buffer[..n as usize].iter().map(|b| *b as u16)); // câu trả lời chỉ có ASCII
    }
    Some((status, answer))
}
