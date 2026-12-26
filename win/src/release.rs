//! Đọc câu trả lời của GitHub về bản mới nhất.
use core::cmp::Ordering;

pub struct Release<'a> {
    pub version: &'a str,
    pub url: &'a str,
}

/// Chỉ lấy hai giá trị nên không cần đọc cả JSON. Đọc sai cũng không sao: file tải về còn phải đúng chữ ký.
pub fn parse(json: &[u8]) -> Option<Release<'_>> {
    let json = core::str::from_utf8(json).ok()?;
    let version = json.split_once("\"tag_name\"")?.1.split('"').nth(1)?;
    if version.is_empty() || version.len() > 20 || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') { return None }
    let end = json.find("/TShot.exe\"")? + "/TShot.exe".len();
    let start = json[..end].rfind('"')? + 1;
    Some(Release { version, url: &json[start..end] })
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
    fn github_answer() {
        let json = r#"{"url":"https://x/1","tag_name": "1.3.0","assets":[{"name":"TShot.dmg","browser_download_url":"https://x/1.3.0/TShot.dmg"},
            {"name":"TShot.exe","browser_download_url":"https://x/1.3.0/TShot.exe"}],"body":"Get \"TShot.exe\" “now”"}"#;
        let new = parse(json.as_bytes()).unwrap();
        assert!(new.version == "1.3.0" && new.url == "https://x/1.3.0/TShot.exe");
        for bad in ["", "{}", "Not Found", &json.replace("1.3.0\",", "v1.3\","), &json.replace("TShot.exe\"}", "Other.exe\"}")] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }
}
