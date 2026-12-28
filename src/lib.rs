//! Calma: a light, unhurried task list written in Rust.

mod app;
mod clock;
#[cfg(test)]
mod contrast;
mod filter;
mod glass;
mod ics;
mod import;
mod model;
mod stats;
mod storage;
mod system;
mod view;
#[cfg(any(test, target_os = "android", target_os = "ios"))]
mod widget;
mod wrapped;

/// Code generated from `ui/*.slint`.
#[allow(clippy::all)]
mod ui {
    slint::include_modules!();
}

pub use app::start;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android: slint::android::AndroidApp) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    let private = android.internal_data_path();
    let watch = |event: &PollEvent<'_>| {
        if matches!(event, PollEvent::Main(MainEvent::GainedFocus)) {
            app::focused();
        }
    };
    if slint::android::init_with_event_listener(android, watch).is_ok() {
        let _ = start(private);
    }
}

/// Called by `packaging/ios/App/main.swift` with the folder that the widgets also read.
///
/// # Safety
/// `private` must be a C string.
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
unsafe extern "C" fn calma_start(private: *const std::ffi::c_char) {
    // SAFETY: promised by the caller.
    let private = unsafe { std::ffi::CStr::from_ptr(private) };
    let private = private.to_str().ok().map(Into::into);
    if let Err(e) = start(private) {
        eprintln!("Calma: {e}");
    }
}

#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
extern "C" fn calma_focused() {
    app::focused();
}
