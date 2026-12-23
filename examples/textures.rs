//! What finding out a game's real resolution costs it, measured on a hidden test program that holds as many textures as a
//! big game, and makes new ones while it draws. It also says whether the right size was found.
//! cargo run --release --example textures -- [DirectX 11 or 12] [textures held] [made each frame] [rounds]
#[cfg(windows)]
mod game {
    use std::time::{Duration, Instant};
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::Interface;

    pub struct Game {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
        allocator: ID3D12CommandAllocator,
        list: ID3D12GraphicsCommandList,
        fence: ID3D12Fence,
        value: u64,
        heap: ID3D12Heap,
        rtv: ID3D12DescriptorHeap,
        _targets: Vec<ID3D12Resource>,
        held: Vec<ID3D12Resource>,
        fresh: std::collections::VecDeque<ID3D12Resource>,
        pub streams: usize,
    }
    pub fn buffer(size: u64) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        }
    }
    fn texture(w: u64, h: u32, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w,
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: flags,
            ..Default::default()
        }
    }
    impl Game {
        pub fn new() -> Game {
            unsafe {
                windows::Win32::Media::timeBeginPeriod(1);
                let mut device: Option<ID3D12Device> = None;
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
                let device = device.unwrap();
                let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()).unwrap();
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                list.Close().unwrap();
                let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
                let mut heap: Option<ID3D12Heap> = None;
                let d = D3D12_HEAP_DESC {
                    SizeInBytes: 64 << 20,
                    Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    Alignment: 65536,
                    Flags: D3D12_HEAP_FLAG_NONE,
                };
                device.CreateHeap(&d, &mut heap).unwrap();
                let hp = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                let targets: Vec<ID3D12Resource> = super::TARGETS
                    .iter()
                    .map(|(w, h, depth)| {
                        let flags = if *depth { D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL } else { D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET };
                        let mut t = texture(u64::from(*w), *h, flags);
                        if *depth {
                            t.Format = DXGI_FORMAT_D32_FLOAT;
                        }
                        let mut out: Option<ID3D12Resource> = None;
                        device.CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &t, D3D12_RESOURCE_STATE_COMMON, None, &mut out).unwrap();
                        out.unwrap()
                    })
                    .collect();
                let rtv: ID3D12DescriptorHeap = device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                        NumDescriptors: 1,
                        ..Default::default()
                    })
                    .unwrap();
                device.CreateRenderTargetView(&targets[0], None, rtv.GetCPUDescriptorHandleForHeapStart());
                let heap = heap.unwrap();
                Game {
                    device,
                    queue,
                    allocator,
                    list,
                    fence,
                    value: 0,
                    heap,
                    rtv,
                    _targets: targets,
                    held: vec![],
                    fresh: Default::default(),
                    streams: 4,
                }
            }
        }
        fn make(&self, i: usize) -> ID3D12Resource {
            let mut r: Option<ID3D12Resource> = None;
            let d = if i.is_multiple_of(3) { buffer(4096) } else { texture(256, 256, D3D12_RESOURCE_FLAG_NONE) };
            // All of them share one piece of memory, so tens of thousands cost next to nothing.
            unsafe { self.device.CreatePlacedResource(&self.heap, ((i % 200) as u64) << 18, &d, D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap() };
            r.unwrap()
        }
        pub fn hold(&mut self, n: usize) {
            while self.held.len() < n {
                let r = self.make(self.held.len());
                self.held.push(r);
            }
            self.held.truncate(n);
        }
        /// One frame. Gives how long each step took: creating, recording, submitting, waiting.
        pub fn frame(&mut self) -> [f64; 4] {
            let mut out = [0.0; 4];
            let mut t = Instant::now();
            let mut lap = |i: usize| {
                out[i] = t.elapsed().as_secs_f64() * 1000.0;
                t = Instant::now();
            };
            unsafe {
                for i in 0..self.streams {
                    let r = self.make(i);
                    self.fresh.push_back(r);
                    if self.fresh.len() > 64 {
                        self.fresh.pop_front();
                    }
                }
                lap(0);
                self.allocator.Reset().unwrap();
                self.list.Reset(&self.allocator, None).unwrap();
                for i in 0..30 {
                    self.list.ClearRenderTargetView(self.rtv.GetCPUDescriptorHandleForHeapStart(), &[i as f32 / 30.0, 0.0, 0.0, 1.0], None);
                }
                self.list.Close().unwrap();
                lap(1);
                self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
                self.value += 1;
                self.queue.Signal(&self.fence, self.value).unwrap();
                lap(2);
                while self.fence.GetCompletedValue() < self.value {
                    std::hint::spin_loop();
                }
                lap(3);
            }
            out
        }
    }
    /// The same with DirectX 11.
    pub struct Old {
        device: ID3D11Device,
        ctx: ID3D11DeviceContext,
        done: ID3D11Query,
        view: ID3D11RenderTargetView,
        _targets: Vec<ID3D11Texture2D>,
        held: Vec<ID3D11Texture2D>,
        fresh: std::collections::VecDeque<ID3D11Texture2D>,
        pub streams: usize,
    }
    impl Old {
        pub fn new() -> Old {
            unsafe {
                windows::Win32::Media::timeBeginPeriod(1);
                let (mut device, mut ctx, mut view, mut done) = (None, None, None, None);
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    Default::default(),
                    Default::default(),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                )
                .unwrap();
                let device: ID3D11Device = device.unwrap();
                let targets: Vec<ID3D11Texture2D> = super::TARGETS
                    .iter()
                    .map(|(w, h, depth)| {
                        let mut t = old_texture(*w, *h, if *depth { D3D11_BIND_DEPTH_STENCIL } else { D3D11_BIND_RENDER_TARGET });
                        if *depth {
                            t.Format = DXGI_FORMAT_D32_FLOAT;
                        }
                        let mut out = None;
                        device.CreateTexture2D(&t, None, Some(&mut out)).unwrap();
                        out.unwrap()
                    })
                    .collect();
                device.CreateRenderTargetView(&targets[0], None, Some(&mut view)).unwrap();
                device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done)).unwrap();
                Old {
                    device,
                    ctx: ctx.unwrap(),
                    done: done.unwrap(),
                    view: view.unwrap(),
                    _targets: targets,
                    held: vec![],
                    fresh: Default::default(),
                    streams: 4,
                }
            }
        }
        fn make(&self) -> ID3D11Texture2D {
            let mut t = None;
            unsafe { self.device.CreateTexture2D(&old_texture(16, 16, D3D11_BIND_SHADER_RESOURCE), None, Some(&mut t)).unwrap() };
            t.unwrap()
        }
        pub fn hold(&mut self, n: usize) {
            while self.held.len() < n {
                self.held.push(self.make());
            }
        }
        pub fn frame(&mut self) -> [f64; 4] {
            let mut out = [0.0; 4];
            let mut t = Instant::now();
            let mut lap = |i: usize| {
                out[i] = t.elapsed().as_secs_f64() * 1000.0;
                t = Instant::now();
            };
            for _ in 0..self.streams {
                let r = self.make();
                self.fresh.push_back(r);
                if self.fresh.len() > 64 {
                    self.fresh.pop_front();
                }
            }
            lap(0);
            unsafe {
                for i in 0..30 {
                    self.ctx.ClearRenderTargetView(&self.view, &[i as f32 / 30.0, 0.0, 0.0, 1.0]);
                }
                lap(1);
                self.ctx.End(&self.done);
                self.ctx.Flush();
                lap(2);
                let mut ok = 0i32;
                while self.ctx.GetData(&self.done, Some((&raw mut ok).cast()), 4, 0).is_ok() && ok == 0 {
                    std::hint::spin_loop();
                }
                lap(3);
            }
            out
        }
    }
    fn old_texture(w: u32, h: u32, bind: D3D11_BIND_FLAG) -> D3D11_TEXTURE2D_DESC {
        D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: bind.0 as u32,
            ..Default::default()
        }
    }
    pub fn wait_until(next: Instant) {
        while Instant::now() < next {
            if next - Instant::now() > Duration::from_millis(3) { std::thread::sleep(Duration::from_millis(1)) } else { std::hint::spin_loop() }
        }
    }
}

/// Width, height, and whether it is for depth: a game that makes 2560×1440 out of 1707×960.
#[cfg(windows)]
const TARGETS: [(u32, u32, bool); 9] = [
    (1712, 960, false),
    (1712, 960, false),
    (1712, 960, false),
    (1712, 960, false),
    (1712, 960, true),
    (2560, 1440, false),
    (2560, 1440, false),
    (856, 480, false),
    (2048, 2048, true),
];

#[cfg(windows)]
fn main() {
    use misfire::win::textures::Textures;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    if std::env::args().nth(1).is_some_and(|a| a == "listen") {
        let number = |i: usize| std::env::args().nth(i).and_then(|a| a.parse::<u32>().ok()).expect("a number");
        std::thread::sleep(Duration::from_millis(300));
        let t = Textures::start(number(2), Some(Duration::from_secs(number(3).into()))).expect("the permission to read frames");
        // Until the game's side is closed.
        let _ = std::io::stdin().read(&mut [0; 1]);
        println!("{:?}", t.drawn((2560, 1440)));
        return;
    }
    let arg = |i: usize, usual: usize| std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(usual);
    let (old, n, streams, rounds) = (arg(1, 12) == 11, arg(2, 40_000), arg(3, 4), arg(4, 3));
    let mut frame: Box<dyn FnMut() -> [f64; 4]> = if old {
        let mut g = game::Old::new();
        g.hold(n);
        g.streams = streams;
        Box::new(move || g.frame())
    } else {
        let mut g = game::Game::new();
        g.hold(n);
        g.streams = streams;
        Box::new(move || g.frame())
    };
    println!("DirectX {}, {n} textures held, {streams} made each frame", if old { 11 } else { 12 });
    // As for a game that was running already, and for one that is just starting.
    let ways = [("nothing", None), ("running", Some(600)), ("starting", Some(1))];
    println!(
        "{:<12}{:>9}{:>8}{:>8}{:>9}   {:<38}usual create   found",
        "", "median", "mean", "99%", "longest", "longest create, record, submit, wait"
    );
    for round in 0..rounds {
        for (name, age) in ways {
            // In a program of its own, like the overlay. Listening from inside the game would change how the game waits.
            let listener = age.map(|age| {
                Command::new(std::env::current_exe().unwrap())
                    .args(["listen", &std::process::id().to_string(), &age.to_string()])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap()
            });
            let (start, mut next, mut v) = (Instant::now(), Instant::now(), vec![]);
            while start.elapsed().as_secs_f32() < 2.5 {
                v.push(frame());
                next += Duration::from_micros(6944);
                game::wait_until(next);
            }
            let mut found = String::new();
            if let Some(mut l) = listener {
                drop(l.stdin.take());
                let _ = l.stdout.take().unwrap().read_to_string(&mut found);
                let _ = l.wait();
            }
            let sorted = |of: &dyn Fn(&[f64; 4]) -> f64| {
                let mut all: Vec<f64> = v.iter().map(of).collect();
                all.sort_by(f64::total_cmp);
                all
            };
            let (all, create) = (sorted(&|f| f.iter().sum()), sorted(&|f| f[0]));
            let worst: Vec<String> = (0..4).map(|i| format!("{:.2}", sorted(&|f| f[i])[all.len() - 1])).collect();
            println!(
                "{:<12}{:>9.3}{:>8.3}{:>8.3}{:>9.2}   {:<38}{:>12.3}   {}",
                format!("{} {name}", round + 1),
                all[all.len() / 2],
                all.iter().sum::<f64>() / all.len() as f64,
                all[all.len() * 99 / 100],
                all[all.len() - 1],
                worst.join("  "),
                create[create.len() / 2],
                found.trim(),
            );
        }
    }
}
#[cfg(not(windows))]
fn main() {}
