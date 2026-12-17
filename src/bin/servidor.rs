//! Servidor dedicado de MineRust (headless, sin ventana ni OpenGL).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = minerust::net::run_dedicated_server(args) {
        eprintln!("[servidor] error: {}", e);
        std::process::exit(1);
    }
}
