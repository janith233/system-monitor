// Disposable process for manual tests. Exits automatically after three minutes.
fn main() {
    println!("Test process PID {}", std::process::id());
    std::thread::sleep(std::time::Duration::from_secs(180));
}
