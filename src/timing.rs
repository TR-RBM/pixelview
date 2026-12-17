#[repr(C)]
struct Timespec {
    seconds: i64,
    nanoseconds: i64,
}

unsafe extern "C" {
    fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
}

const CLOCK_MONOTONIC: i32 = 1;

/// refid: 149
pub fn now_ns() -> u64 {
    let mut time = Timespec { seconds: 0, nanoseconds: 0 };
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut time) };
    time.seconds as u64 * 1_000_000_000 + time.nanoseconds as u64
}

pub fn peak_rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// refid: 150
pub struct Timing {
    enabled: bool,
    input: Option<(&'static str, u64)>,
    first_window: bool,
}

impl Timing {
    pub fn new(enabled: bool) -> Timing {
        Timing { enabled, input: None, first_window: true }
    }

    /// refid: 151
    pub fn input(&mut self, name: &'static str) {
        if self.enabled && self.input.is_none() {
            self.input = Some((name, now_ns()));
        }
    }

    pub fn gate(&self, waited: std::time::Duration, reached: bool) {
        if self.enabled {
            eprintln!("timing gate waited_us={} reached={reached}", waited.as_micros());
        }
    }

    /// refid: 321
    pub fn video(&self, time: f64, frame: (u32, u32)) {
        if self.enabled {
            let (width, height) = frame;
            eprintln!("timing video t_ns={} time={time:.4} frame={width}x{height}", now_ns());
        }
    }

    pub fn forget_input(&mut self) {
        self.input = None;
    }

    /// refid: 152
    pub fn drawn(&mut self, new_image: Option<(u32, u32)>, window: (u32, u32), settled: bool) {
        if !self.enabled {
            return;
        }
        let now = now_ns();
        let rss = peak_rss_kb().unwrap_or(0);
        let (window_width, window_height) = window;
        eprintln!("timing frame t_ns={now} window={window_width}x{window_height}");
        if self.first_window && settled {
            self.first_window = false;
            eprintln!("timing window t_ns={now} peak_rss_kb={rss} window={window_width}x{window_height}");
        }
        if let Some((width, height)) = new_image {
            eprintln!("timing image t_ns={now} width={width} height={height} peak_rss_kb={rss} window={window_width}x{window_height}");
        }
        if let Some((name, since)) = self.input.take() {
            eprintln!("timing input name={name} redraw_us={} t_ns={now}", (now - since) / 1000);
        }
    }
}
