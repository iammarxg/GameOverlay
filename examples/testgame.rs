//! A pretend game for measuring the overlay: a DirectX 11 window with frames of a known length.
//! `cargo run --release --example testgame -- <seconds> <ms per frame, 0 for no limit> [window]`
//! Every 200th frame takes 30 ms longer, so stutter counting can be checked too.
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{Interface, w};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_KEYDOWN || m == WM_DESTROY {
                PostQuitMessage(0);
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    let args: Vec<String> = std::env::args().collect();
    let seconds: f32 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(10.0);
    let ms: f64 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0.0);
    let window = args.get(3).is_some_and(|a| a == "window");
    unsafe {
        let module = GetModuleHandleW(None)?;
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: w!("testgame"), ..Default::default() };
        RegisterClassW(&c);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (style, x, y, wd, ht) = if window { (WS_OVERLAPPEDWINDOW, 200, 120, 1280, 760) } else { (WS_POPUP, 0, 0, sw, sh) };
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("testgame"),
            w!("Test game"),
            style | WS_VISIBLE,
            x,
            y,
            wd,
            ht,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        // Windows only lets the program in front hand over its place, so this one joins it for a moment.
        let (front, me) = (GetWindowThreadProcessId(GetForegroundWindow(), None), GetCurrentThreadId());
        let joined = front != 0 && front != me && AttachThreadInput(front, me, 1) != 0;
        let _ = SetForegroundWindow(hwnd);
        if joined {
            AttachThreadInput(front, me, 0);
        }
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r)?;
        let desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC { Width: r.right as u32, Height: r.bottom as u32, Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..Default::default() },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            OutputWindow: hwnd,
            Windowed: true.into(),
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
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
        let (chain, device, ctx): (IDXGISwapChain, ID3D11Device, ID3D11DeviceContext) = (chain.unwrap(), device.unwrap(), ctx.unwrap());
        chain.cast::<IDXGISwapChain2>().ok();
        let start = Instant::now();
        let (mut frame, mut next) = (0u64, Instant::now());
        let mut times: Vec<f32> = vec![];
        let mut last = Instant::now();
        while start.elapsed().as_secs_f32() < seconds {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            let mut view = None;
            device.CreateRenderTargetView(&back, None, Some(&mut view))?;
            let view = view.unwrap();
            let t = start.elapsed().as_secs_f32();
            ctx.ClearRenderTargetView(&view, &[0.10 + 0.05 * t.sin(), 0.13, 0.25 + 0.05 * (t * 0.7).cos(), 1.0]);
            chain.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok()?;
            frame += 1;
            times.push(last.elapsed().as_secs_f32() * 1000.0);
            last = Instant::now();
            if ms > 0.0 {
                next += Duration::from_secs_f64((ms + if frame.is_multiple_of(200) { 30.0 } else { 0.0 }) / 1000.0);
                // Sleeping isn't exact enough for the last bit.
                while Instant::now() < next {
                    if next - Instant::now() > Duration::from_millis(3) {
                        std::thread::sleep(Duration::from_millis(1));
                    } else {
                        std::hint::spin_loop();
                    }
                }
            }
        }
        times.remove(0);
        let n = times.len();
        let mean = times.iter().sum::<f32>() / n as f32;
        times.sort_by(f32::total_cmp);
        let worst = &times[n - (n / 100).max(1)..];
        let low = 1000.0 * worst.len() as f32 / worst.iter().sum::<f32>();
        println!(
            "frames {n}, FPS {:.1}, median {:.2} ms, 1% low {low:.1}, longest {:.1} ms, long frames {}",
            1000.0 / mean,
            times[n / 2],
            times[n - 1],
            frame / 200
        );
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
