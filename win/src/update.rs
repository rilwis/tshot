//! Tải bản mới từ GitHub, kiểm tra chữ ký, rồi thay file .exe đang chạy.
use crate::http;
use crate::image::push;
use crate::release;
use alloc::vec::Vec;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

/// Nơi có TShot.exe và TShot.exe.sig của bản mới nhất. Phải có dấu / ở cuối.
pub const FEED: &str = "https://github.com/rilwis/tshot/releases/latest/download/";
/// Khóa công khai ECDSA P-256 (X rồi Y). Khóa riêng ở .signing/update.pem, mất nó thì các bản đã cài không cập nhật được nữa.
static PUBLIC_KEY: &[u8; 64] = include_bytes!("../update.pub");

pub enum Found {
    /// Không hỏi được, thử lại sau.
    Unknown,
    Nothing,
    /// Đã tải và kiểm tra xong, nằm cạnh file đang chạy.
    Ready,
    /// Có bản này nhưng không tải, kiểm tra hay ghi được.
    Failed(Vec<u16>),
}

/// Đường dẫn file đang chạy, thêm `tail` và số 0 ở cuối.
pub unsafe fn exe(tail: &str) -> Vec<u16> {
    let mut path = [0u16; 1024];
    let n = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), path.len() as u32) as usize;
    let mut path = path[..n].to_vec();
    push(&mut path, tail);
    path.push(0);
    path
}

/// Chạy ở luồng phụ. `feed` không có số 0 ở cuối.
pub unsafe fn check(feed: &[u16]) -> Found {
    let url = |name| {
        let mut url = feed.to_vec();
        push(&mut url, name);
        url
    };
    let mut file = Vec::new();
    let Some(status) = http::request(&url("TShot.exe.sig"), None, &mut file, 1024) else { return Found::Unknown };
    // Bản trước lúc này đã thoát hẳn nên xóa được.
    DeleteFileW(exe(".old").as_ptr());
    if status != 200 { return if status == 404 { Found::Nothing } else { Found::Unknown } }
    let Some(new) = release::parse(&file) else { return Found::Nothing };
    if !release::is_newer(new.version, env!("CARGO_PKG_VERSION")) { return Found::Nothing }

    // Chữ ký tính trên "<phiên bản>\n" rồi tới file, để không ai đưa lại được một bản cũ có chữ ký thật.
    let mut data = new.version.as_bytes().to_vec();
    data.push(b'\n');
    let start = data.len();
    if http::request(&url("TShot.exe"), None, &mut data, 16 << 20) == Some(200) && signed(&data, &new.signature) && write(&data[start..]) {
        return Found::Ready;
    }
    let mut version = Vec::new();
    push(&mut version, new.version);
    Found::Failed(version)
}

unsafe fn signed(data: &[u8], signature: &[u8; 64]) -> bool {
    let mut hash = [0u8; 32];
    if BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), 32) != 0 { return false }
    let mut blob = [0u8; 72]; // BCRYPT_ECCKEY_BLOB rồi tới khóa
    blob[..4].copy_from_slice(&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob[4] = 32;
    blob[8..].copy_from_slice(PUBLIC_KEY);
    let mut key = null_mut();
    if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, null_mut(), BCRYPT_ECCPUBLIC_BLOB, &mut key, blob.as_ptr(), 72, 0) != 0 { return false }
    let status = BCryptVerifySignature(key, null(), hash.as_ptr(), 32, signature.as_ptr(), 64, 0);
    BCryptDestroyKey(key);
    status == 0
}

unsafe fn write(data: &[u8]) -> bool {
    let path = exe(".new");
    let file = CreateFileW(path.as_ptr(), GENERIC_WRITE, 0, null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, null_mut());
    if file == INVALID_HANDLE_VALUE { return false }
    let mut written = 0;
    let ok = WriteFile(file, data.as_ptr(), data.len() as u32, &mut written, null_mut()) != 0 && written as usize == data.len();
    CloseHandle(file);
    if !ok { DeleteFileW(path.as_ptr()); }
    ok
}

/// Windows không cho ghi đè file .exe đang chạy nhưng cho đổi tên nó.
pub unsafe fn replace() -> bool {
    let (now, old, new) = (exe(""), exe(".old"), exe(".new"));
    if MoveFileExW(now.as_ptr(), old.as_ptr(), MOVEFILE_REPLACE_EXISTING) == 0 { return false }
    if MoveFileExW(new.as_ptr(), now.as_ptr(), 0) != 0 { return true }
    MoveFileExW(old.as_ptr(), now.as_ptr(), 0);
    false
}
