//! Một yêu cầu HTTP bằng WinHTTP, chạy ở luồng phụ vì hàm chờ tới khi có kết quả.
use crate::image::push;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { if !self.0.is_null() { WinHttpCloseHandle(self.0); } }
    }
}

/// GET, hoặc POST một ảnh `(dữ liệu, đuôi file)`. `url` không có số 0 ở cuối.
/// Nối câu trả lời vào `answer`, dừng khi quá `limit` byte. Trả về mã trạng thái.
pub unsafe fn request(url: &[u16], image: Option<(&[u8], &str)>, answer: &mut Vec<u8>, limit: usize) -> Option<u32> {
    let mut parts: URL_COMPONENTS = zeroed();
    parts.dwStructSize = size_of::<URL_COMPONENTS>() as u32;
    parts.dwHostNameLength = 1; // khác 0: xin con trỏ tới phần này trong `url`
    parts.dwUrlPathLength = 1;
    if WinHttpCrackUrl(url.as_ptr(), url.len() as u32, 0, &mut parts) == 0 { return None }
    let part = |start: *const u16, length: u32| {
        let mut part = core::slice::from_raw_parts(start, length as usize).to_vec();
        part.push(0);
        part
    };
    let (host, path) = (part(parts.lpszHostName, parts.dwHostNameLength), part(parts.lpszUrlPath, parts.dwUrlPathLength));
    let secure = if parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { 0 };

    let session = Handle(WinHttpOpen(w!("TShot"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
    WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
    let connection = Handle(WinHttpConnect(session.0, host.as_ptr(), parts.nPort, 0));
    let method = if image.is_some() { w!("POST") } else { w!("GET") };
    let request = Handle(WinHttpOpenRequest(connection.0, method, path.as_ptr(), null(), null(), null(), secure));
    let mut header = Vec::new();
    let (mut body, mut size) = (null(), 0);
    if let Some((data, ext)) = image {
        push(&mut header, "Content-Type: image/");
        push(&mut header, &ext[1..]);
        (body, size) = (data.as_ptr() as *const c_void, data.len() as u32);
    }
    let headers = if header.is_empty() { null() } else { header.as_ptr() };
    if WinHttpSendRequest(request.0, headers, header.len() as u32, body, size, size, 0) == 0
        || WinHttpReceiveResponse(request.0, null_mut()) == 0 { return None }

    let (mut status, mut length) = (0u32, 4u32);
    WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as *mut c_void, &mut length, null_mut());
    let mut buffer = [0u8; 2048];
    while answer.len() < limit {
        let mut n = 0;
        if WinHttpReadData(request.0, buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32, &mut n) == 0 { return None }
        if n == 0 { break }
        answer.extend_from_slice(&buffer[..n as usize]);
    }
    Some(status)
}
