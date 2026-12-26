//! kampfbuch.exe – dünne Hülle um die Bibliothek (src/lib.rs), die auch die Desktop-App nutzt.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kampfbuch::run(kampfbuch::parse_args(&args));
}
