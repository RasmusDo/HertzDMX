use std::sync::mpsc::channel;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
    fn mach_absolute_time() -> u64;
    fn mach_wait_until(deadline: u64) -> i32;
}
fn report(name: &str, wait: impl Fn() + Send + 'static, exact: bool) {
    let name = name.to_string();
    spawn(move || {
        if exact { println!("qos {}", unsafe { pthread_set_qos_class_self_np(0x21, 0) }); }
        let mut gaps = Vec::new();
        for _ in 0..200 { let t = Instant::now(); wait(); gaps.push(t.elapsed().as_micros() as f64 / 1000.0); }
        gaps.sort_by(f64::total_cmp);
        println!("{name}: median {:.1} p90 {:.1} max {:.1} ms", gaps[100], gaps[180], gaps[199]);
    }).join().unwrap();
}
fn main() {
    for exact in [false, true] {
        let (_keep, inbox) = channel::<()>();
        report("sleep 25", || sleep(Duration::from_millis(25)), exact);
        report("recv_timeout 25", move || { let _ = inbox.recv_timeout(Duration::from_millis(25)); }, exact);
        report("mach_wait_until 25 (24 MHz clock)", || unsafe { mach_wait_until(mach_absolute_time() + 600_000); }, exact);
        report("busy 25", || { let t = Instant::now(); while t.elapsed() < Duration::from_millis(25) {} }, exact);
    }
}
