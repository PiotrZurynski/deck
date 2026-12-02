//! Test nadajnika dla "Deck Virtual Camera": wysyła obraz testowy (paski + ruchomy pasek + czerwony róg lewy-górny,
//! żeby było widać orientację). Użycie: vcamtest.exe [ścieżka\do\softcam.dll]
use libloading::{Library, Symbol};
use std::{ffi::c_void, time::{Duration, Instant}};

const W: usize = 1280;
const H: usize = 720;

fn main() {
    let dll = std::env::args().nth(1).unwrap_or_else(|| "softcam.dll".into());
    unsafe {
        let lib = Library::new(&dll).expect("nie można załadować softcam.dll");
        let create: Symbol<unsafe extern "C" fn(i32, i32, f32) -> *mut c_void> = lib.get(b"scCreateCamera").unwrap();
        let send: Symbol<unsafe extern "C" fn(*mut c_void, *const c_void)> = lib.get(b"scSendFrame").unwrap();
        let conn: Symbol<unsafe extern "C" fn(*mut c_void) -> bool> = lib.get(b"scIsConnected").unwrap();
        let cam = create(W as i32, H as i32, 30.0);
        if cam.is_null() {
            eprintln!("scCreateCamera zwróciło null (inna instancja już działa?)");
            return;
        }
        println!("Kamera działa ({W}x{H}@30). Ctrl+C kończy.");
        let colors: [[u8; 3]; 7] = [[255,255,255],[0,255,255],[255,255,0],[0,255,0],[255,0,255],[0,0,255],[255,0,0]]; // RGB
        let mut buf = vec![0u8; W * H * 3];
        let t0 = Instant::now();
        let mut last = false;
        loop {
            let t = t0.elapsed().as_secs_f32();
            let bar = ((t * 200.0) as usize) % W;
            for y in 0..H {
                for x in 0..W {
                    let c = colors[x * 7 / W];
                    let mut px = if y < H * 3 / 4 { c } else { [40, 40, 40] };
                    if x >= bar && x < bar + 12 { px = [0, 0, 0]; }
                    if x < 80 && y < 80 { px = [255, 0, 0]; } // czerwony kwadrat = lewy górny róg
                    let i = (y * W + x) * 3;
                    buf[i] = px[2]; buf[i + 1] = px[1]; buf[i + 2] = px[0]; // BGR
                }
            }
            send(cam, buf.as_ptr() as *const c_void);   // sam pilnuje tempa 30 fps
            let now = conn(cam);
            if now != last { println!("{}", if now { "aplikacja połączona" } else { "aplikacja rozłączona" }); last = now; }
            let _ = Duration::from_millis(0);
        }
    }
}
