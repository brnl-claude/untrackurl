//! `cargo run --example clean -- <url>`: clean a URL from the command line.
fn main() {
    let cleaner = untrackurl::engine::Cleaner::new().expect("valid rules");
    for arg in std::env::args().skip(1) {
        match cleaner.clean(&arg) {
            Ok(c) => println!("{}", serde_json::to_string_pretty(&c).unwrap()),
            Err(e) => eprintln!("{arg}: {e}"),
        }
    }
}
