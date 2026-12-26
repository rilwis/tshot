//! Biên dịch phần nén của libwebp cho Windows bằng clang, chỉ cần các header rút gọn trong vendor/libc/.
//! Tạo file .res có icon, manifest và thông tin phiên bản.
use std::{env, fs, path::{Path, PathBuf}, process::Command, thread};

fn main() {
    // Hai app dùng chung một số phiên bản. Hai biến môi trường dành cho việc thử tự cập nhật.
    for name in ["APP_VERSION", "APP_UPDATE_KEY"] { println!("cargo:rerun-if-env-changed={name}") }
    for path in ["build.rs", "app.manifest", "icon.res", "update-key.bin", "../mac/Resources/Info.plist", "vendor/libc", "vendor/libwebp", "../shared/webp.c", "../shared/webp.h"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let plist = fs::read_to_string("../mac/Resources/Info.plist").unwrap();
    let version = env::var("APP_VERSION").unwrap_or_else(|_| {
        let rest = plist.split("<key>CFBundleShortVersionString</key><string>").nth(1).unwrap();
        rest.split('<').next().unwrap().to_string()
    });
    println!("cargo:rustc-env=APP_VERSION={version}");
    let key = env::var("APP_UPDATE_KEY").unwrap_or("update-key.bin".into());
    println!("cargo:rustc-env=APP_UPDATE_KEY={}", fs::canonicalize(key).unwrap().display());

    if env::var("CARGO_CFG_WINDOWS").is_err() { return }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let mut files = vec![PathBuf::from("../shared/webp.c")];
    for folder in ["vendor/libwebp/src/enc", "vendor/libwebp/src/dsp", "vendor/libwebp/src/utils", "vendor/libwebp/sharpyuv"] {
        let mut found: Vec<_> = Path::new(folder).read_dir().unwrap().map(|f| f.unwrap().path()).collect();
        found.retain(|f| f.extension().is_some_and(|e| e == "c"));
        found.sort();
        files.append(&mut found);
    }
    let objects: Vec<_> = (0..files.len()).map(|i| out.join(format!("{i}.obj"))).collect();
    let work: Vec<_> = files.iter().zip(&objects).collect();
    let threads = thread::available_parallelism().map_or(4, |n| n.get());
    thread::scope(|scope| {
        for part in work.chunks(work.len().div_ceil(threads)) {
            let target = &target;
            scope.spawn(move || for (file, object) in part {
                let status = Command::new("clang")
                    .args(["-target", target, "-c", "-Oz", "-ffreestanding", "-DNDEBUG", "-DHAVE_CONFIG_H", "-ffunction-sections", "-fdata-sections"])
                    .args(["-include", "stdint.h", "-Ivendor/libc", "-Ivendor/libwebp", "-Ivendor/libwebp/src", "-o"]).arg(object).arg(file).status().expect("clang is required");
                assert!(status.success(), "{}", file.display());
            });
        }
    });
    for object in &objects { println!("cargo:rustc-link-arg-bins={}", object.display()) }

    let mut res = fs::read("icon.res").unwrap();
    resource(&mut res, 24, &fs::read("app.manifest").unwrap());
    resource(&mut res, 16, &version_info(&version));
    let file = out.join("app.res");
    fs::write(&file, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

/// Thêm một mục vào file .res, dạng như trong shared/icon/icon.py.
fn resource(res: &mut Vec<u8>, kind: u16, data: &[u8]) {
    for n in [data.len() as u32, 32] { res.extend(n.to_le_bytes()) }
    for n in [0xFFFF, kind, 0xFFFF, 1, 0, 0, 0x1030, 0x409, 0, 0, 0, 0] { res.extend(n.to_le_bytes()) }
    res.extend(data);
    pad(res);
}

fn pad(data: &mut Vec<u8>) { data.resize(data.len().next_multiple_of(4), 0) }

/// Thông tin hiện ở Properties > Details của file.
fn version_info(version: &str) -> Vec<u8> {
    let mut n: Vec<u32> = version.split('.').map(|n| n.parse().unwrap()).collect();
    n.resize(4, 0);
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16 | n[3]);
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let text = [("FileDescription", "TShot"), ("ProductName", "TShot"), ("FileVersion", version), ("ProductVersion", version),
        ("LegalCopyright", "Copyright © Tran Ngoc Tuan Anh, rilwis.com")].map(|(key, value)| block(key, true, &utf16(value), &[]));
    block("VS_VERSION_INFO", false, &fixed, &[
        block("StringFileInfo", true, &[], &[block("040904B0", true, &[], &text)]),
        block("VarFileInfo", true, &[], &[block("Translation", false, &[9, 4, 0xB0, 4], &[])]),
    ])
}

fn utf16(text: &str) -> Vec<u8> { text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }

fn block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = vec![0; 6];
    data.extend(utf16(key));
    pad(&mut data);
    data.extend(value);
    for child in children { pad(&mut data); data.extend(child) }
    let sizes = [data.len(), if text { value.len() / 2 } else { value.len() }, text as usize];
    for (i, n) in sizes.iter().enumerate() { data[i * 2..i * 2 + 2].copy_from_slice(&(*n as u16).to_le_bytes()) }
    data
}
