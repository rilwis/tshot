//! TShot cho Windows. Không dùng std hay CRT để file .exe nhỏ nhất có thể.
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#![cfg_attr(not(windows), allow(dead_code))]
extern crate alloc;

#[cfg(any(windows, test))]
mod annotation;
#[cfg(any(windows, test))]
mod editor;
#[cfg(any(windows, test))]
mod image;
#[cfg(any(windows, test))]
mod release;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod export;
#[cfg(windows)]
mod http;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod upload;

#[cfg(not(windows))]
fn main() {}
