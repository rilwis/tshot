//! Đọc TShot.exe.sig: "<phiên bản> <chữ ký dạng hex>". `build.sh release` tạo file này.
use core::cmp::Ordering;

pub struct Release<'a> {
    pub version: &'a str,
    pub signature: [u8; 64],
}

pub fn parse(file: &[u8]) -> Option<Release<'_>> {
    let (version, hex) = core::str::from_utf8(file).ok()?.trim_end().split_once(' ')?;
    if version.is_empty() || version.len() > 20 || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') || hex.len() != 128 { return None }
    let mut signature = [0; 64];
    for (byte, pair) in signature.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let digit = |b: u8| (b as char).to_digit(16);
        *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(Release { version, signature })
}

pub fn is_newer(a: &str, b: &str) -> bool {
    let number = |s: Option<&str>| s.and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() { return false }
        match number(x).cmp(&number(y)) {
            Ordering::Equal => {}
            order => return order == Ordering::Greater,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        for (a, b) in [("1.2.1", "1.2.0"), ("1.10.0", "1.9.9"), ("2", "1.9"), ("1.2.0.1", "1.2")] {
            assert!(is_newer(a, b) && !is_newer(b, a), "{a} {b}");
        }
        assert!(!is_newer("1.2.0", "1.2.0") && !is_newer("1.2", "1.2.0"));
    }

    #[test]
    fn signature_file() {
        let hex = "0aFF".repeat(32);
        let release = format!("1.3.0 {hex}\n");
        let release = parse(release.as_bytes()).unwrap();
        assert!(release.version == "1.3.0" && release.signature[..3] == [0x0a, 0xff, 0x0a]);
        for bad in ["", "1.3.0", "Not Found", &format!("v1.3 {hex}"), &format!(" {hex}"), &format!("1.3.0 {}", &hex[2..]), &format!("1.3.0 zz{}", &hex[2..])] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }
}
