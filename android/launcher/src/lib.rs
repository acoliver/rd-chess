#![cfg(target_os = "android")]

use winit::platform::android::activity::AndroidApp;

// The Android activity glue calls this symbol using Rust's ABI.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    if let Err(error) = chess3d::retained::run_android_title(app) {
        eprintln!("Chess3D startup failed: {error}");
    }
}
