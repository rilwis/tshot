//! Biên dịch phần nén của libwebp cho Windows bằng clang, chỉ cần các header rút gọn trong vendor/libc/.
use std::{env, path::{Path, PathBuf}, process::Command, thread};

fn main() {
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
    println!("cargo:rustc-link-arg-bins={}", env::current_dir().unwrap().join("icon.res").display());
    for path in ["build.rs", "icon.res", "vendor/libc", "vendor/libwebp", "../shared/webp.c", "../shared/webp.h"] { println!("cargo:rerun-if-changed={path}") }
}
