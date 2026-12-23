#![windows_subsystem = "windows"]

fn main() {
    // Lets the installer confirm that the binary starts on this system.
    if std::env::args().any(|a| a == "--version") {
        println!("Calma {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(e) = calma::start(None) {
        eprintln!("Calma: {e}");
        std::process::exit(1);
    }
}
