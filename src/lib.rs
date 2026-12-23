//! Calma: a light, unhurried task list written in Rust.

mod app;
mod clock;
#[cfg(test)]
mod contrast;
mod filter;
mod ics;
mod import;
mod model;
mod stats;
mod storage;
mod system;
mod view;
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
    let private = android.internal_data_path();
    if slint::android::init(android).is_ok() {
        let _ = start(private);
    }
}
