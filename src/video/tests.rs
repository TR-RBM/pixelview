//! refid: 193

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Error, Event, Options, Seek, Video};

mod robust;

const THUMB_WIDTH: usize = 480;
const THUMB_HEIGHT: usize = 270;
const THUMB_BYTES: usize = THUMB_WIDTH * THUMB_HEIGHT * 3;
const BLOCK: usize = 4;
/// refid: 194
const BANDS: usize = 27;
const FPS: f64 = 30.0;

/// refid: 195
const TORN_MARGIN: f64 = 0.2;
/// refid: 196
const NEIGHBOUR_RATIO: f64 = 2.0;

#[repr(C)]
struct Timeval {
    seconds: i64,
    microseconds: i64,
}

#[repr(C)]
struct Rusage {
    user: Timeval,
    system: Timeval,
    rest: [i64; 14],
}

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanoseconds: i64,
}

unsafe extern "C" {
    fn getrusage(who: i32, usage: *mut Rusage) -> i32;
    fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn sysconf(name: i32) -> i64;
}

const RUSAGE_SELF: i32 = 0;
const CLOCK_THREAD_CPUTIME_ID: i32 = 3;
const SIGKILL: i32 = 9;
const SC_CLK_TCK: i32 = 2;

fn process_cpu() -> Duration {
    let mut usage = Rusage { user: Timeval { seconds: 0, microseconds: 0 }, system: Timeval { seconds: 0, microseconds: 0 }, rest: [0; 14] };
    unsafe { getrusage(RUSAGE_SELF, &mut usage) };
    let micros = |time: &Timeval| time.seconds as u64 * 1_000_000 + time.microseconds as u64;
    Duration::from_micros(micros(&usage.user) + micros(&usage.system))
}

fn thread_cpu() -> Duration {
    let mut time = Timespec { seconds: 0, nanoseconds: 0 };
    unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut time) };
    Duration::new(time.seconds as u64, time.nanoseconds as u32)
}

fn helper_cpu(pid: u32) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat[stat.rfind(')')? + 2..].split_whitespace().collect();
    let ticks: u64 = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    let per_second = unsafe { sysconf(SC_CLK_TCK) }.max(1) as u64;
    Some(Duration::from_nanos(ticks * 1_000_000_000 / per_second))
}

fn status_kb(pid: u32, key: &str) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status.lines().find(|line| line.starts_with(key))?.split_whitespace().nth(1)?.parse().ok()
}

fn helper() -> PathBuf {
    if let Some(path) = std::env::var_os("PIXELVIEW_VIDEO_HELPER") {
        return PathBuf::from(path);
    }
    let test = std::env::current_exe().unwrap();
    test.parent().and_then(Path::parent).unwrap().join(super::HELPER)
}

fn video(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/videos").join(name)
}

fn options(width: u32, height: u32) -> Options {
    let mut options = Options::new(width, height);
    options.helper = Some(helper());
    options.audio_output = Some("null".into());
    options.decoder_threads = std::env::var("PIXELVIEW_VIDEO_THREADS").ok().and_then(|threads| threads.parse().ok());
    options.block_for_target_time = std::env::var("PIXELVIEW_VIDEO_BLOCK").ok().map(|block| block == "yes");
    options
}

/// refid: 197
fn thumbnail(pixels: &[u32], stride: usize) -> Vec<u8> {
    reduce(pixels, stride, BLOCK)
}

fn reduce(pixels: &[u32], stride: usize, block: usize) -> Vec<u8> {
    let count = (block * block) as u32;
    let mut thumb = vec![0u8; THUMB_BYTES];
    for y in 0..THUMB_HEIGHT {
        for x in 0..THUMB_WIDTH {
            let mut sums = [0u32; 3];
            for row in 0..block {
                let start = (y * block + row) * stride + x * block;
                for &pixel in &pixels[start..start + block] {
                    sums[0] += (pixel >> 16) & 0xff;
                    sums[1] += (pixel >> 8) & 0xff;
                    sums[2] += pixel & 0xff;
                }
            }
            let at = (y * THUMB_WIDTH + x) * 3;
            for channel in 0..3 {
                thumb[at + channel] = ((sums[channel] + count / 2) / count) as u8;
            }
        }
    }
    thumb
}

fn mad(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y) as u64).sum();
    sum as f64 / a.len() as f64
}

fn band_mads(a: &[u8], b: &[u8]) -> [f64; BANDS] {
    let band = THUMB_BYTES / BANDS;
    std::array::from_fn(|index| mad(&a[index * band..(index + 1) * band], &b[index * band..(index + 1) * band]))
}

struct References {
    frames: Vec<Vec<u8>>,
}

/// refid: 198
struct Comparison {
    /// refid: 199
    distances: Vec<f64>,
    nearest: usize,
    /// refid: 200
    torn_score: f64,
}

impl References {
    fn load(name: &str) -> References {
        let path = video(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}; run tests/make_videos.sh", path.display()));
        assert_eq!(bytes.len() % THUMB_BYTES, 0);
        References { frames: bytes.chunks(THUMB_BYTES).map(<[u8]>::to_vec).collect() }
    }

    fn compare(&self, thumb: &[u8]) -> Comparison {
        let bands: Vec<[f64; BANDS]> = self.frames.iter().map(|frame| band_mads(thumb, frame)).collect();
        let distances: Vec<f64> = bands.iter().map(|row| row.iter().sum::<f64>() / BANDS as f64).collect();
        let nearest = (0..distances.len()).min_by(|&a, &b| distances[a].total_cmp(&distances[b])).unwrap();
        let torn_score = (0..BANDS)
            .map(|band| bands[nearest][band] - bands.iter().map(|row| row[band]).fold(f64::MAX, f64::min))
            .fold(0.0, f64::max);
        Comparison { distances, nearest, torn_score }
    }

    fn nearest(&self, thumb: &[u8]) -> usize {
        self.compare(thumb).nearest
    }
}

/// refid: 201
fn torn(top: &[u8], bottom: &[u8]) -> Vec<u8> {
    let half = THUMB_HEIGHT / 2 * THUMB_WIDTH * 3;
    let mut frame = top.to_vec();
    frame[half..].copy_from_slice(&bottom[half..]);
    frame
}

struct Received {
    thumb: Vec<u8>,
    time: f64,
    arrived: Instant,
}

fn percentile(sorted: &[f64], share: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = ((share * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    sorted[rank - 1]
}

/// refid: 202
fn analyse<I: Sync, T: Send>(items: &[I], work: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    let chunk = items.len().div_ceil(cores).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items.chunks(chunk).map(|part| scope.spawn(|| part.iter().map(&work).collect::<Vec<T>>())).collect();
        handles.into_iter().flat_map(|handle| handle.join().unwrap()).collect()
    })
}

fn play(name: &str) {
    let references = References::load(&name.replace(".mp4", ".rgb"));
    let (width, height) = (1920, 1080);
    let spawned = Instant::now();
    let mut video = Video::start(&video(name), options(width, height)).unwrap();
    let pid = video.pid();
    let mut received: Vec<Received> = Vec::new();
    let mut first_frame = None;
    let mut cpu_start = None;
    let mut thumb_cpu = Duration::ZERO;
    let mut helper_start = None;
    let deadline = spawned + Duration::from_secs(30);
    // refid: 203
    let mut ended: Option<Instant> = None;
    loop {
        assert!(Instant::now() < deadline, "no end of file within 30 s");
        let wait = match ended {
            Some(at) => match Duration::from_millis(500).checked_sub(at.elapsed()) {
                Some(left) => left,
                None => break,
            },
            None => Duration::from_secs(5),
        };
        match video.next_event(wait).unwrap() {
            Some(Event::Frame(frame)) => {
                let arrived = Instant::now();
                if first_frame.is_none() {
                    first_frame = Some(arrived - spawned);
                    cpu_start = Some(process_cpu());
                    helper_start = helper_cpu(pid);
                }
                let before = thread_cpu();
                let thumb = thumbnail(video.pixels(&frame), frame.stride);
                thumb_cpu += thread_cpu() - before;
                received.push(Received { thumb, time: frame.time, arrived });
                video.release(frame).unwrap();
            }
            Some(Event::EndOfFile) => ended = ended.or(Some(Instant::now())),
            Some(_) => {}
            None if ended.is_some() => break,
            None => panic!("no event for 5 s"),
        }
    }
    let viewer_cpu = process_cpu() - cpu_start.unwrap() - thumb_cpu;
    let helper_used = helper_cpu(pid).unwrap() - helper_start.unwrap();
    let helper_peak_kb = status_kb(pid, "VmHWM:").unwrap();
    let helper_shared_kb = status_kb(pid, "RssShmem:").unwrap_or(0);
    let threads = helper_threads(pid);
    video.request_stats().unwrap();
    let stats = loop {
        if let Some(Event::Stats(stats)) = video.next_event(Duration::from_secs(5)).unwrap() {
            break stats;
        }
    };
    drop(video);

    let intervals = received.len().saturating_sub(1).max(1) as f64;
    let mut gaps: Vec<f64> = received.windows(2).map(|pair| (pair[1].arrived - pair[0].arrived).as_secs_f64() * 1000.0).collect();
    gaps.sort_by(f64::total_cmp);

    let last = references.frames.len() - 1;
    let results = analyse(&received, |frame| {
        let comparison = references.compare(&frame.thumb);
        let own = ((frame.time * FPS).round().max(0.0) as usize).min(last);
        let neighbours = [own.checked_sub(1), Some(own + 1).filter(|&next| next <= last)];
        let nearest_neighbour = neighbours.iter().flatten().map(|&index| comparison.distances[index]).fold(f64::MAX, f64::min);
        let ratio = nearest_neighbour / comparison.distances[own].max(1e-9);
        (comparison.nearest, own, comparison.distances[comparison.nearest], ratio, comparison.torn_score)
    });
    let shown: Vec<usize> = results.iter().map(|result| result.0).collect();
    let mut distinct = shown.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let missing: Vec<usize> = (0..=last).filter(|index| distinct.binary_search(index).is_err()).collect();
    let unmatched = results.iter().filter(|result| result.4 > TORN_MARGIN).count();
    let order_failures = results.iter().filter(|result| result.0 != result.1 || result.3 < NEIGHBOUR_RATIO).count();
    let time_off: Vec<i64> = results.iter().map(|result| result.0 as i64 - result.1 as i64).collect();
    let backwards = shown.windows(2).filter(|pair| pair[1] <= pair[0]).count();
    let ratios = sorted(results.iter().map(|result| result.3).collect());
    let nearest = sorted(results.iter().map(|result| result.2).collect());
    let scores = sorted(results.iter().map(|result| result.4).collect());

    // refid: 204
    let torn_frames: Vec<Vec<u8>> = (0..received.len().saturating_sub(1))
        .filter(|&index| results[index].0 != results[index + 1].0)
        .step_by(5)
        .map(|index| torn(&received[index].thumb, &received[index + 1].thumb))
        .collect();
    let torn_scores = sorted(analyse(&torn_frames, |thumb| references.compare(thumb).torn_score));
    let torn_detected = torn_scores.iter().filter(|&&score| score > TORN_MARGIN).count();

    println!("video {name} -> {width}x{height}, helper pid {pid}");
    println!("  frames received {} of {} in the file, {} distinct, missing {missing:?}", received.len(), references.frames.len(), distinct.len());
    println!("  frames matching no reference (torn or broken): {unmatched}");
    println!(
        "  frame order control: {order_failures} failures (the reference named by the frame time must be nearest and its neighbours at least {NEIGHBOUR_RATIO}x farther); frames out of order {backwards}"
    );
    println!(
        "  distance to the nearest reference: median {:.3}, max {:.3}; neighbour ratio min {:.2}, median {:.2}",
        percentile(&nearest, 0.5),
        percentile(&nearest, 1.0),
        percentile(&ratios, 0.0),
        percentile(&ratios, 0.5)
    );
    println!(
        "  frame time minus content: {} frames at 0, {} at -1, {} at +1, {} further",
        time_off.iter().filter(|&&off| off == 0).count(),
        time_off.iter().filter(|&&off| off == -1).count(),
        time_off.iter().filter(|&&off| off == 1).count(),
        time_off.iter().filter(|&&off| off.abs() > 1).count()
    );
    println!(
        "  torn score (margin {TORN_MARGIN}): received frames median {:.3}, max {:.3}; {} frames torn from received neighbours: min {:.3}, median {:.3}, detected {torn_detected}",
        percentile(&scores, 0.5),
        percentile(&scores, 1.0),
        torn_frames.len(),
        percentile(&torn_scores, 0.0),
        percentile(&torn_scores, 0.5)
    );
    println!(
        "  gap between frames: median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        percentile(&gaps, 0.5),
        percentile(&gaps, 0.95),
        percentile(&gaps, 1.0)
    );
    println!(
        "  viewer CPU per frame {:.4} ms (frame analysis of the test excluded: {:.3} ms per frame)",
        viewer_cpu.as_secs_f64() * 1000.0 / intervals,
        thumb_cpu.as_secs_f64() * 1000.0 / received.len() as f64
    );
    println!("  helper CPU per frame {:.2} ms; {threads}", helper_used.as_secs_f64() * 1000.0 / intervals);
    println!("  helper peak RSS {:.1} MiB (shared frame memory in it now {:.1} MiB)", helper_peak_kb as f64 / 1024.0, helper_shared_kb as f64 / 1024.0);
    println!("  spawn to first frame {:.1} ms", first_frame.unwrap().as_secs_f64() * 1000.0);
    println!(
        "  mpv: avsync {:.4} s, dropped by output {}, by decoder {}, delayed {}",
        stats.avsync, stats.dropped_by_output, stats.dropped_by_decoder, stats.delayed
    );

    assert_eq!(torn_detected, torn_frames.len(), "the check would not see a torn frame");
    assert_eq!(unmatched, 0, "frames match no reference");
    assert_eq!(order_failures, 0, "frame order control failed");
    assert!(received.len() * 100 >= references.frames.len() * 95, "fewer than 95 % of the frames arrived");
}

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values
}

/// refid: 205
fn helper_threads(pid: u32) -> String {
    let per_second = unsafe { sysconf(SC_CLK_TCK) }.max(1) as u64;
    let mut threads: Vec<(u64, String)> = std::fs::read_dir(format!("/proc/{pid}/task"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|task| {
            let stat = std::fs::read_to_string(task.path().join("stat")).ok()?;
            let name = stat[stat.find('(')? + 1..stat.rfind(')')?].to_string();
            let fields: Vec<&str> = stat[stat.rfind(')')? + 2..].split_whitespace().collect();
            let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
            Some((ticks * 1000 / per_second, name))
        })
        .collect();
    threads.sort_by(|a, b| b.cmp(a));
    let shown: Vec<String> = threads.iter().take(8).map(|(ms, name)| format!("{name} {ms} ms")).collect();
    format!("{} threads, busiest: {}", threads.len(), shown.join(", "))
}

#[test]
#[ignore = "needs tests/make_videos.sh and the helper; plays 10 s"]
fn play_1080p() {
    play("h264-1080p30.mp4");
}

#[test]
#[ignore = "needs tests/make_videos.sh and the helper; plays 10 s"]
fn play_2160p_at_1080p() {
    play("h264-2160p30.mp4");
}

#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn start_to_first_frame() {
    for name in ["h264-1080p30.mp4", "h264-2160p30.mp4"] {
        let mut times: Vec<f64> = (0..7)
            .map(|_| {
                let spawned = Instant::now();
                let mut video = Video::start(&video(name), options(1920, 1080)).unwrap();
                loop {
                    if let Some(Event::Frame(_)) = video.next_event(Duration::from_secs(5)).unwrap() {
                        return spawned.elapsed().as_secs_f64() * 1000.0;
                    }
                }
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{name}: spawn to first frame, 7 runs: median {:.1} ms, min {:.1} ms, max {:.1} ms", times[3], times[0], times[6]);
    }
}

/// refid: 206
fn collect(video: &mut Video, limit: Duration, mut until: impl FnMut(&Event) -> bool) -> (Vec<Vec<u8>>, Vec<Event>) {
    let end = Instant::now() + limit;
    let mut frames = Vec::new();
    let mut events = Vec::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let Some(event) = video.next_event(left).unwrap() else { break };
        let stop = until(&event);
        match event {
            Event::Frame(frame) => {
                frames.push(thumbnail(video.pixels(&frame), frame.stride));
                video.release(frame).unwrap();
            }
            other => events.push(other),
        }
        if stop {
            break;
        }
    }
    (frames, events)
}

/// refid: 207
fn seek(video: &mut Video, seconds: f64, mode: Seek) -> (f64, Vec<Vec<u8>>, Duration) {
    let started = Instant::now();
    video.seek(seconds, mode).unwrap();
    let (mut frames, events) = collect(video, Duration::from_secs(3), |event| matches!(event, Event::Position(_)));
    let took = started.elapsed();
    let position = events.iter().find_map(|event| if let Event::Position(seconds) = event { Some(*seconds) } else { None }).unwrap();
    frames.extend(collect(video, Duration::from_millis(500), |_| false).0);
    (position, frames, took)
}

#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn pause_seek_and_step() {
    let references = References::load("h264-1080p30.rgb");
    let identify = |thumb: &[u8]| references.nearest(thumb) as i64;
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    let (frames, _) = collect(&mut video, Duration::from_secs(5), |_| false);
    assert!(frames.len() > 100, "only {} frames in 5 s", frames.len());

    video.pause().unwrap();
    let (before_ack, _) = collect(&mut video, Duration::from_secs(2), |event| matches!(event, Event::Paused(true)));
    let (while_paused, _) = collect(&mut video, Duration::from_secs(1), |_| false);
    println!("pause: {} frames between the command and its confirmation, {} frames in the 1 s after it", before_ack.len(), while_paused.len());
    assert!(while_paused.is_empty(), "frames arrived while paused");

    let target = 5.0;
    let (position, frames, took) = seek(&mut video, target, Seek::Absolute);
    let shown = identify(frames.last().expect("no frame after the seek"));
    let wanted = (target * FPS).round() as i64;
    println!(
        "seek to {target} s: position {position:.4} s, frame shown {shown} (wanted {wanted}), {} frames after the seek, {:.1} ms to the position",
        frames.len(),
        took.as_secs_f64() * 1000.0
    );
    assert!((position - target).abs() <= 1.0 / FPS + 1e-6, "position {position} not within one frame of {target}");
    assert!((shown - wanted).abs() <= 1, "frame {shown} shown after a seek to frame {wanted}");

    video.step_forward().unwrap();
    let (stepped, _) = collect(&mut video, Duration::from_millis(1000), |_| false);
    let after = stepped.last().map(|thumb| identify(thumb));
    println!("step forward: {} frames, frame {after:?} after frame {shown}", stepped.len());
    assert_eq!(stepped.len(), 1, "a step must deliver exactly one frame");
    assert_eq!(after, Some(shown + 1));

    video.step_back().unwrap();
    let (stepped, _) = collect(&mut video, Duration::from_millis(1000), |_| false);
    let back = stepped.last().map(|thumb| identify(thumb));
    println!("step back: {} frames, frame {back:?}", stepped.len());
    assert_eq!(back, Some(shown));

    let (position, frames, took) = seek(&mut video, 2.0, Seek::Relative);
    let relative = identify(frames.last().expect("no frame after the relative seek"));
    println!(
        "seek +2 s from frame {shown}: position {position:.4} s, frame {relative}, {} frames after the seek, {:.1} ms to the position",
        frames.len(),
        took.as_secs_f64() * 1000.0
    );
    assert!((relative - (shown + 60)).abs() <= 1);
    assert!((position - (shown + 60) as f64 / FPS).abs() <= 1.0 / FPS + 1e-6);

    video.set_size(960, 540).unwrap();
    let resized = loop {
        match video.next_event(Duration::from_secs(2)).unwrap() {
            Some(Event::Frame(frame)) => break frame,
            Some(_) => {}
            None => panic!("no frame after a size change"),
        }
    };
    let size = (resized.width, resized.height, resized.stride);
    let small = identify(&reduce(video.pixels(&resized), resized.stride, 2));
    video.release(resized).unwrap();
    video.set_size(1920, 1080).unwrap();
    let (frames, _) = collect(&mut video, Duration::from_millis(500), |_| false);
    let large = frames.iter().map(|thumb| identify(thumb)).collect::<Vec<i64>>();
    println!("size 960x540 while paused: frame {}x{}, stride {} pixels, frame {small}; back at 1920x1080: frames {large:?}", size.0, size.1, size.2);
    assert_eq!((size.0, size.1, small), (960, 540, relative));
    assert_eq!(large, vec![relative]);

    video.set_volume(50.0).unwrap();
    video.set_mute(true).unwrap();
    video.request_stats().unwrap();
    let (_, events) = collect(&mut video, Duration::from_secs(2), |event| matches!(event, Event::Stats(_)));
    let stats = events.into_iter().find_map(|event| if let Event::Stats(stats) = event { Some(stats) } else { None }).unwrap();
    println!("volume {} mute {}", stats.volume, stats.mute);
    assert_eq!((stats.volume, stats.mute), (50.0, true));

    video.play().unwrap();
    let (frames, _) = collect(&mut video, Duration::from_secs(1), |_| false);
    let order: Vec<i64> = frames.iter().map(|thumb| identify(thumb)).collect();
    println!("play again: {} frames in 1 s, first {:?}", frames.len(), order.first());
    assert!(frames.len() >= 20);
    assert!(order.windows(2).all(|pair| pair[1] > pair[0]));
}

#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn killed_helper_gives_an_error() {
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    let held = loop {
        if let Some(Event::Frame(frame)) = video.next_event(Duration::from_secs(5)).unwrap() {
            break frame;
        }
    };
    let killed = Instant::now();
    assert_eq!(unsafe { kill(video.pid() as i32, SIGKILL) }, 0);
    let error = loop {
        assert!(killed.elapsed() < Duration::from_secs(5), "no error 5 s after the kill");
        match video.next_event(Duration::from_millis(100)) {
            Ok(Some(Event::Frame(frame))) => video.release(frame).unwrap_or(()),
            Ok(_) => {}
            Err(error) => break error,
        }
    };
    let took = killed.elapsed();
    println!("killed helper: error after {:.2} ms: {error}", took.as_secs_f64() * 1000.0);
    assert!(matches!(error, Error::Ended(_)));
    assert!(took < Duration::from_secs(1));
    assert_eq!(video.play(), Err(error.clone()));
    assert_eq!(video.release(held), Err(error));
}

#[test]
#[ignore = "needs the helper"]
fn missing_libmpv_gives_an_error() {
    let mut options = options(1920, 1080);
    options.libmpv = Some("libmpv.so.999".into());
    let started = Instant::now();
    let mut video = Video::start(&video("h264-1080p30.mp4"), options).unwrap();
    let error = loop {
        assert!(started.elapsed() < Duration::from_secs(5));
        if let Err(error) = video.next_event(Duration::from_secs(1)) {
            break error;
        }
    };
    println!("missing libmpv after {:.1} ms: {error}", started.elapsed().as_secs_f64() * 1000.0);
    assert!(matches!(&error, Error::Helper(text) if text.contains("libmpv.so.999") && text.contains("could not be loaded")));
}

#[test]
#[ignore = "needs the helper"]
fn missing_file_gives_an_error() {
    let error = Video::start(Path::new("/nonexistent/video.mp4"), options(1920, 1080)).err().unwrap();
    println!("missing file: {error}");
    assert!(matches!(error, Error::NotAFile(_)));
    let empty = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/video-empty-{}.mp4", std::process::id()));
    std::fs::write(&empty, b"").unwrap();
    let mut video = Video::start(&empty, options(1920, 1080)).unwrap();
    let error = loop {
        if let Err(error) = video.next_event(Duration::from_secs(5)) {
            break error;
        }
    };
    let _ = std::fs::remove_file(&empty);
    println!("empty file: {error}");
    assert!(matches!(error, Error::Helper(_)));
}

#[test]
fn missing_helper_gives_an_error() {
    let mut options = Options::new(640, 360);
    options.helper = Some(PathBuf::from("/nonexistent/pixelview-video"));
    let error = Video::start(Path::new("video.mp4"), options).err().unwrap();
    assert_eq!(error.to_string(), "The video player /nonexistent/pixelview-video was not found");
}

#[test]
fn a_size_above_the_slots_is_refused() {
    let mut options = Options::new(1920, 1080);
    options.max_width = 1280;
    options.helper = Some(PathBuf::from("/bin/true"));
    let error = Video::start(Path::new("video.mp4"), options).err().unwrap();
    assert!(matches!(error, Error::SizeTooLarge { .. }));
}
