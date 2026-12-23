//! Prints what this PC reports, and what a program draws: `cargo run --example probe -- [process id] [seconds]`
#[cfg(windows)]
fn main() {
    use gameoverlay::{
        stats::{Stats, limit},
        win::{frames, markers, sensors},
    };
    use std::time::{Duration, Instant};
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u32>().expect("numbers only"));
    let (pid, seconds) = (args.next().unwrap_or(0), args.next().unwrap_or(3));
    let mut s = sensors::Sensors::new();
    let want = sensors::Want { busiest_thread: pid != 0 };
    s.read(pid, want);
    let mut feed = (pid != 0).then(|| frames::Feed::new(pid, Instant::now()));
    let marks = (pid != 0).then(|| markers::Markers::start(pid)).flatten();
    println!("markers: {}", if marks.is_some() { "listening" } else { "off" });
    let mut stats = Stats::default();
    for _ in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        let t = Instant::now();
        let pc = s.read(pid, want);
        println!("sensors took {:?}", t.elapsed());
        if let Some(r) = &mut feed {
            r.read(false, |f| stats.push(f));
            println!("{:?} {:?} {:?}", r.state, r.api, r.present_mode);
            if let Some(f) = stats.read(marks.as_ref().and_then(|m| m.per_second())) {
                println!("{f:?}\nlimit {:?}", limit(&stats, &f, &pc, 144.0));
            }
        } else {
            println!("{pc:#?}");
        }
    }
}
#[cfg(not(windows))]
fn main() {}
