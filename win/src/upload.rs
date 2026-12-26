//! Gửi ảnh tới server/index.php và nhận về link.
use crate::http;
use crate::image::{push, push_number};
use alloc::vec::Vec;

/// Đổi cùng lúc với server/index.php và mac/Sources/Upload.swift. Phải có dấu / ở cuối.
pub const SERVER: &str = "https://tshot.link/";

fn text(s: &str) -> Vec<u16> {
    let mut out = Vec::new();
    push(&mut out, s);
    out
}

/// `server` không có số 0 ở cuối. Trả về link, hoặc lý do lỗi.
pub unsafe fn send(data: &[u8], ext: &str, server: &[u16]) -> Result<Vec<u16>, Vec<u16>> {
    let mut answer = Vec::new();
    let Some(status) = http::request(server, Some((data, ext)), &mut answer, 4096) else { return Err(text("The server can't be reached.")) };
    let answer: Vec<u16> = answer.iter().map(|b| *b as u16).collect(); // câu trả lời chỉ có ASCII
    if status == 201 && answer.starts_with(server) { return Ok(answer) }
    // Script trả lời bằng một câu ngắn; trang lỗi của web server thì không đưa cho người dùng.
    if status >= 400 && !answer.is_empty() && answer.len() < 200 && !answer.contains(&(b'<' as u16)) { return Err(answer) }
    let mut reason = text("The server gave an unexpected answer (");
    push_number(&mut reason, status, 1);
    push(&mut reason, ").");
    Err(reason)
}
