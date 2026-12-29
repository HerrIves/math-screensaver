//! Optional host library for Apple's ScreenSaverView bundle. The default app
//! remains the same standalone winit executable on all platforms.
#![cfg(feature = "macos-saver")]
#![allow(dead_code)]
mod app;
mod camera;
mod curve;
mod gpu;
mod host;
#[cfg(target_os = "macos")]
mod macos_display;
#[cfg(any(target_os = "macos", test))]
mod macos_saver;
mod math_layout;
mod saver_scene;
mod storage;
mod tour;
