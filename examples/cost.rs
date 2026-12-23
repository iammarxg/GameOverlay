//! What the overlay's readings cost a game, measured on frames drawn into a window that is never shown.
//!   cargo run --release --example cost -- sensors [seconds]      each sensor on its own, against doing nothing
//!   cargo run --release --example cost -- start <PresentMon.exe> [rounds]      the moment reading frames begins and ends
//!   cargo run --release --example cost -- frames <PresentMon.exe> [rounds]      reading frames, against not reading them
#[cfg(windows)]
mod game {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{s, w};

    const SHADER: &str = "
        float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1); }
        float4 ps(float4 p : SV_Position) : SV_Target {
            float2 a = p.xy * 0.001, b = a;
            for (int i = 0; i < 400; i++) b = float2(sin(b.x * 1.3 + a.y), cos(b.y * 1.7 - a.x)) + a;
            return float4(b, 0, 1);
        }";

    pub struct Game {
        chain: IDXGISwapChain,
        ctx: ID3D11DeviceContext,
        done: ID3D11Query,
        pub draws: u32,
        present: bool,
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    impl Game {
        pub fn new() -> windows::core::Result<Game> {
            unsafe {
                // Like games do, so that short waits stay short.
                windows::Win32::Media::timeBeginPeriod(1);
                let module = GetModuleHandleW(None)?;
                let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: w!("hidden game"), ..Default::default() };
                RegisterClassW(&c);
                // No WS_VISIBLE: nothing appears on the screen.
                let hwnd = CreateWindowExW(
                    Default::default(),
                    w!("hidden game"),
                    w!("Hidden game"),
                    WS_POPUP,
                    0,
                    0,
                    1920,
                    1080,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )?;
                let desc = DXGI_SWAP_CHAIN_DESC {
                    BufferDesc: DXGI_MODE_DESC { Width: 1920, Height: 1080, Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..Default::default() },
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 1,
                    OutputWindow: hwnd,
                    Windowed: true.into(),
                    // The old way of showing frames isn't held to the screen's rhythm when the window is hidden.
                    SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                    Flags: 0,
                };
                let (mut chain, mut device, mut ctx) = (None, None, None);
                D3D11CreateDeviceAndSwapChain(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    Default::default(),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&desc),
                    Some(&mut chain),
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                )?;
                let (chain, device, ctx) = (chain.unwrap(), device.unwrap(), ctx.unwrap());
                let t = D3D11_TEXTURE2D_DESC {
                    Width: 512,
                    Height: 512,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                };
                let (mut target, mut view) = (None, None);
                device.CreateTexture2D(&t, None, Some(&mut target))?;
                device.CreateRenderTargetView(&target.unwrap(), None, Some(&mut view))?;
                let compile = |entry, model| {
                    let mut code = None;
                    D3DCompile(SHADER.as_ptr().cast(), SHADER.len(), None, None, None, entry, model, 0, 0, &mut code, None).map(|_| code.unwrap())
                };
                let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
                let (mut vs, mut ps) = (None, None);
                device.CreateVertexShader(bytes(&compile(s!("vs"), s!("vs_5_0"))?), None, Some(&mut vs))?;
                device.CreatePixelShader(bytes(&compile(s!("ps"), s!("ps_5_0"))?), None, Some(&mut ps))?;
                ctx.VSSetShader(&vs.unwrap(), None);
                ctx.PSSetShader(&ps.unwrap(), None);
                ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: 512.0, Height: 512.0, MaxDepth: 1.0, ..Default::default() }]));
                ctx.OMSetRenderTargets(Some(&[view]), None);
                let mut done = None;
                device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))?;
                Ok(Game { chain, ctx, done: done.unwrap(), draws: 1, present: true })
            }
        }

        /// Finds how many draws keep the graphics card busy for `ms`.
        pub fn load(&mut self, ms: f64) {
            self.present = false;
            self.draws = 20;
            // The card needs a moment of work to leave its idle clocks.
            let start = Instant::now();
            while start.elapsed().as_secs_f32() < 2.0 {
                self.frame();
            }
            let mut t: Vec<f64> = (0..100).map(|_| self.frame().1).collect();
            t.sort_by(f64::total_cmp);
            self.draws = ((20.0 * ms / t[50]) as u32).max(1);
        }
        pub fn light(&mut self) {
            self.draws = 0;
        }

        /// Draws one frame and waits for it. Gives when it started and how many milliseconds it took.
        pub fn frame(&self) -> (Instant, f64) {
            let start = Instant::now();
            unsafe {
                for _ in 0..self.draws {
                    self.ctx.Draw(3, 0);
                }
                if self.present {
                    let _ = self.chain.Present(0, DXGI_PRESENT(0));
                }
                self.ctx.End(&self.done);
                self.ctx.Flush();
                let mut ok = 0i32;
                while self.ctx.GetData(&self.done, Some((&raw mut ok).cast()), 4, 0).is_ok() && ok == 0 {
                    std::hint::spin_loop();
                }
            }
            (start, start.elapsed().as_secs_f64() * 1000.0)
        }

        pub fn wait_until(next: Instant) {
            while Instant::now() < next {
                if next - Instant::now() > Duration::from_millis(3) { std::thread::sleep(Duration::from_millis(1)) } else { std::hint::spin_loop() }
            }
        }
    }
}

#[cfg(windows)]
fn main() {
    use game::Game;
    use gameoverlay::live::Pc;
    use gameoverlay::win::sensors::{Part, Sensors};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    let args: Vec<String> = std::env::args().collect();
    let mut g = Game::new().expect("a graphics card");
    let pick = |v: &[f64], share: f64| v[((v.len() as f64 * share) as usize).min(v.len() - 1)];

    if args.get(1).is_some_and(|a| a == "sensors") {
        let seconds: f32 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(50.0);
        g.load(4.0);
        let stop = AtomicBool::new(false);
        let (frames, calls) = std::thread::scope(|s| {
            let calls = s.spawn(|| {
                let mut sensors = Sensors::new();
                let pid = std::process::id();
                let mut p = Pc::default();
                let mut calls: Vec<(Option<Part>, Instant, Instant)> = vec![];
                let mut order: Vec<Option<Part>> = vec![];
                let mut seed = 0x2545_F491_4F6C_DD1Du64;
                while !stop.load(Ordering::Relaxed) {
                    if order.is_empty() {
                        order = std::iter::once(None).chain(Part::ALL.map(Some)).collect();
                        for i in (1..order.len()).rev() {
                            seed ^= seed << 13;
                            seed ^= seed >> 7;
                            seed ^= seed << 17;
                            order.swap(i, (seed % (i as u64 + 1)) as usize);
                        }
                    }
                    let part = order.pop().unwrap();
                    let a = Instant::now();
                    if let Some(x) = part {
                        sensors.read_part(x, pid, &mut p);
                    }
                    calls.push((part, a, Instant::now()));
                    std::thread::sleep(Duration::from_millis(18));
                }
                println!("{p:?}\n");
                calls
            });
            let start = Instant::now();
            let mut frames = vec![];
            let mut next = Instant::now();
            while start.elapsed().as_secs_f32() < seconds {
                frames.push(g.frame());
                next += Duration::from_micros(6944);
                Game::wait_until(next);
            }
            stop.store(true, Ordering::Relaxed);
            (frames, calls.join().unwrap())
        });
        let mut all: Vec<f64> = frames.iter().map(|f| f.1).collect();
        all.sort_by(f64::total_cmp);
        println!(
            "{} draws a frame, {} frames, median {:.3} ms, 99% {:.3} ms, longest {:.2} ms\n",
            g.draws,
            all.len(),
            pick(&all, 0.5),
            pick(&all, 0.99),
            all[all.len() - 1]
        );
        println!("{:<15}{:>6}{:>11}{:>11}{:>13}{:>13}{:>13}", "", "calls", "call ms", "99%", "frame mean", "frame 95%", "worst");
        for part in std::iter::once(None).chain(Part::ALL.map(Some)) {
            let (mut took, mut hit) = (vec![], vec![]);
            // The first two calls also open things.
            for (_, a, b) in calls.iter().filter(|c| c.0 == part).skip(2) {
                took.push((*b - *a).as_secs_f64() * 1000.0);
                // Every frame that was being drawn at some moment of the call.
                let i = frames.partition_point(|f| f.0 + Duration::from_secs_f64(f.1 / 1000.0) < *a);
                let worst = frames[i..].iter().take_while(|f| f.0 <= *b).map(|f| f.1).reduce(f64::max);
                hit.extend(worst);
            }
            took.sort_by(f64::total_cmp);
            hit.sort_by(f64::total_cmp);
            if hit.is_empty() {
                continue;
            }
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let name = part.map_or("(nothing)".into(), |p| format!("{p:?}"));
            println!(
                "{name:<15}{:>6}{:>11.3}{:>11.3}{:>13.3}{:>13.3}{:>13.3}",
                hit.len(),
                pick(&took, 0.5),
                pick(&took, 0.99),
                mean(&hit),
                pick(&hit, 0.95),
                hit[hit.len() - 1]
            );
        }
        return;
    }

    let exe = args.get(2).expect("where PresentMon is");
    let rounds: usize = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(4);
    let pid = std::process::id().to_string();
    if args[1] == "start" {
        use std::os::windows::process::CommandExt;
        g.load(3.0);
        let ways: [(&str, &[&str]); 6] = [
            ("nothing", &[]),
            ("light", &["--no_track_input", "--no_track_gpu", "--no_track_display"]),
            ("display", &["--no_track_input", "--no_track_gpu"]),
            ("display, types", &["--no_track_input", "--no_track_gpu", "--track_frame_type", "--track_pc_latency"]),
            ("GPU", &["--no_track_input", "--no_track_display"]),
            ("full", &["--track_frame_type", "--track_pc_latency"]),
        ];
        let mut seen: [Vec<Vec<f64>>; 12] = Default::default();
        for _ in 0..rounds {
            for (i, (_, options)) in ways.iter().enumerate() {
                let (ended, end) = std::sync::mpsc::channel::<()>();
                let options: Vec<String> = options.iter().map(|o| o.to_string()).collect();
                let (exe, pid) = (exe.clone(), pid.clone());
                // Away from the drawing, as in the real program.
                let t = std::thread::spawn(move || {
                    if options.is_empty() {
                        return;
                    }
                    let base = [
                        "--process_id",
                        &pid,
                        "--output_stdout",
                        "--no_console_stats",
                        "--session_name",
                        "GameOverlay cost",
                        "--stop_existing_session",
                    ];
                    let null = std::process::Stdio::null;
                    let mut c = std::process::Command::new(&exe)
                        .args(base)
                        .args(&options)
                        .stdin(null())
                        .stdout(null())
                        .stderr(null())
                        .creation_flags(0x0800_0000)
                        .spawn()
                        .unwrap();
                    let _ = end.recv();
                    let _ = std::process::Command::new("logman")
                        .args(["stop", "GameOverlay cost", "-ets"])
                        .stdout(null())
                        .creation_flags(0x0800_0000)
                        .status();
                    let _ = c.wait();
                });
                for part in 0..2 {
                    if part == 1 {
                        let _ = ended.send(());
                    }
                    let (start, mut next, mut v) = (Instant::now(), Instant::now(), vec![]);
                    while start.elapsed().as_secs_f32() < [1.1, 0.6][part] {
                        v.push(g.frame().1);
                        next += Duration::from_micros(6944);
                        Game::wait_until(next);
                    }
                    seen[i * 2 + part].push(v);
                }
                let _ = t.join();
            }
        }
        println!("{:<22}{:>12}{:>10}{:>28}", "", "median ms", "99%", "longest frame, each round");
        for (i, rounds) in seen.iter().enumerate() {
            let mut all: Vec<f64> = rounds.iter().flatten().copied().collect();
            all.sort_by(f64::total_cmp);
            let worst: Vec<String> = rounds.iter().map(|v| format!("{:.1}", v.iter().copied().fold(0.0, f64::max))).collect();
            println!(
                "{:<22}{:>12.3}{:>10.3}    {}",
                format!("{} {}", ways[i / 2].0, ["start", "end"][i % 2]),
                pick(&all, 0.5),
                pick(&all, 0.99),
                worst.join(" ")
            );
        }
        return;
    }
    g.light();
    let base = [
        "--process_id",
        &pid,
        "--output_stdout",
        "--no_console_stats",
        "--session_name",
        "GameOverlay cost",
        "--stop_existing_session",
        "--terminate_on_proc_exit",
    ];
    let ways: [(&str, Option<&[&str]>); 5] = [
        ("not reading", None),
        ("everything", Some(&["--track_frame_type", "--track_pc_latency"])),
        ("no GPU, input", Some(&["--track_frame_type", "--track_pc_latency", "--no_track_input", "--no_track_gpu"])),
        ("GPU, no display", Some(&["--no_track_input", "--no_track_display"])),
        ("presents only", Some(&["--no_track_input", "--no_track_gpu", "--no_track_display"])),
    ];
    let mut times: [Vec<f64>; 5] = Default::default();
    let mut cpu = [0.0f64; 5];
    let mut lines = [0usize; 5];
    for _ in 0..rounds {
        for (i, (_, options)) in ways.iter().enumerate() {
            use std::os::windows::process::CommandExt;
            let child = options.map(|o| {
                std::process::Command::new(exe)
                    .args(base)
                    .args(o)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .creation_flags(0x0800_0000)
                    .spawn()
                    .expect("PresentMon")
            });
            let mut child = child;
            let reader = child.as_mut().map(|c| {
                let out = c.stdout.take().unwrap();
                std::thread::spawn(move || std::io::BufRead::lines(std::io::BufReader::with_capacity(1 << 16, out)).count())
            });
            let warm = Instant::now();
            while warm.elapsed().as_secs_f32() < 1.0 {
                g.frame();
                std::thread::sleep(Duration::from_micros(500));
            }
            let before = child.as_ref().map_or(0.0, cpu_time);
            let start = Instant::now();
            let mut next = start;
            // About 1,000 FPS: far above any real game, so small costs add up to something measurable.
            while start.elapsed().as_secs_f32() < 2.0 {
                times[i].push(g.frame().1);
                next += Duration::from_micros(1000);
                Game::wait_until(next);
            }
            if let Some(mut c) = child {
                cpu[i] += cpu_time(&c) - before;
                let _ = c.kill();
                let _ = c.wait();
                lines[i] += reader.unwrap().join().unwrap();
            }
        }
    }
    println!("{:<15}{:>8}{:>12}{:>10}{:>10}{:>10}{:>18}{:>9}", "", "frames", "median ms", "mean", "99%", "99.9%", "its CPU, % core", "rows");
    for (i, (name, _)) in ways.iter().enumerate() {
        let v = &mut times[i];
        v.sort_by(f64::total_cmp);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        println!(
            "{name:<15}{:>8}{:>12.4}{mean:>10.4}{:>10.3}{:>10.3}{:>18.2}{:>9}",
            v.len(),
            pick(v, 0.5),
            pick(v, 0.99),
            pick(v, 0.999),
            cpu[i] / (rounds as f64 * 2.0) * 100.0,
            lines[i]
        );
    }
}

#[cfg(windows)]
fn cpu_time(c: &std::process::Child) -> f64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::FILETIME;
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    unsafe { windows_sys::Win32::System::Threading::GetProcessTimes(c.as_raw_handle(), a, b, k, u) };
    let n = |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e7;
    n(t[2]) + n(t[3])
}

#[cfg(not(windows))]
fn main() {}
