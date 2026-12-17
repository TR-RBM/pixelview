//! refid: 250

use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;

use super::*;

fn fake_helper(name: &str, script: &str) -> PathBuf {
    // refid: 288
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/video-fakes").join(std::process::id().to_string());
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// refid: 251
fn start_fake(name: &str, script: &str) -> Video {
    let path = fake_helper(name, script);
    for _ in 0..50 {
        let mut options = Options::new(1920, 1080);
        options.helper = Some(path.clone());
        match Video::start(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")), options) {
            Err(Error::Start(text)) if text.contains("busy") => std::thread::sleep(Duration::from_millis(20)),
            result => return result.unwrap(),
        }
    }
    panic!("{name} stayed busy");
}

fn kill_pid(pid: u32) {
    if pid != 0 {
        unsafe { kill(pid as i32, SIGKILL) };
    }
}

/// refid: 252
fn first_error(video: &mut Video, limit: Duration) -> Option<Error> {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        match video.next_event(Duration::from_millis(50)) {
            Err(error) => return Some(error),
            Ok(Some(Event::Frame(frame))) => drop(frame),
            Ok(_) => {}
        }
    }
    None
}

/// refid: 253
#[test]
fn commands_and_drop_never_block() {
    let (sender, results) = mpsc::channel();
    std::thread::spawn(move || {
        let mut video = start_fake("sleeper", "exec sleep 30");
        sender.send(("pid", video.pid())).unwrap();
        for _ in 0..10_000 {
            let _ = video.set_size(100, 100);
        }
        sender.send(("commands", 0)).unwrap();
        drop(video);
        sender.send(("dropped", 0)).unwrap();
    });
    let (_, pid) = results.recv_timeout(Duration::from_secs(5)).unwrap();
    let commands = results.recv_timeout(Duration::from_secs(5));
    let dropped = results.recv_timeout(Duration::from_secs(2));
    kill_pid(pid);
    println!("10 000 commands to a helper that reads none: {commands:?}; drop: {dropped:?}");
    assert!(commands.is_ok(), "the commands blocked");
    assert!(dropped.is_ok(), "drop blocked");
}

/// refid: 254
#[test]
fn an_endless_line_is_a_protocol_error() {
    let mut video = start_fake("endless", "head -c 50000000 /dev/zero | tr '\\0' a\nexec sleep 30");
    let pid = video.pid();
    let error = first_error(&mut video, Duration::from_secs(5));
    kill_pid(pid);
    println!("50 MB without a newline: {error:?}");
    assert!(matches!(error, Some(Error::Protocol(_))), "{error:?}");
}

/// refid: 255
#[test]
#[ignore = "measures the memory of the test process; run alone"]
fn a_flood_keeps_memory_bounded() {
    let before = status_kb(std::process::id(), "VmRSS:").unwrap();
    let video = start_fake("flood", "exec yes 'duration 1'");
    std::thread::sleep(Duration::from_secs(3));
    let after = status_kb(std::process::id(), "VmRSS:").unwrap();
    kill_pid(video.pid());
    println!("3 s of 'duration 1' lines not taken: RSS {before} kB -> {after} kB");
    assert!(after < before + 32 * 1024, "memory grew by {} kB", after - before);
}

/// refid: 256
#[test]
fn invalid_output_is_a_protocol_error_at_once() {
    let mut video = start_fake("invalid", "printf '\\377\\n'\nexec sleep 9");
    let pid = video.pid();
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let result = video.next_event(Duration::ZERO);
    let took = started.elapsed();
    kill_pid(pid);
    println!("invalid UTF-8: {result:?} after {:.1} ms", took.as_secs_f64() * 1000.0);
    assert!(matches!(result, Err(Error::Protocol(_))), "{result:?}");
    assert!(took < Duration::from_millis(50));
}

/// refid: 257
#[test]
fn closed_output_never_waits_on_the_caller() {
    let mut video = start_fake("closer", "exec 1>&-\nexec sleep 9");
    let pid = video.pid();
    let end = Instant::now() + Duration::from_secs(3);
    let mut longest = Duration::ZERO;
    let mut error = None;
    while Instant::now() < end && error.is_none() {
        let started = Instant::now();
        let result = video.next_event(Duration::ZERO);
        longest = longest.max(started.elapsed());
        error = result.err();
        std::thread::sleep(Duration::from_millis(5));
    }
    kill_pid(pid);
    println!("closed output: {error:?}, longest call {:.1} ms", longest.as_secs_f64() * 1000.0);
    assert!(error.is_some());
    assert!(longest < Duration::from_millis(50), "a call waited {longest:?}");
}

/// refid: 258
#[test]
fn frame_sizes_are_checked() {
    for (name, line) in [("zero", "frame 0 0 0 0 0"), ("tall", "frame 0 2073600 1 8294400 0"), ("wide", "frame 0 1921 1080 7744 0")] {
        let mut video = start_fake(&format!("size-{name}"), &format!("echo '{line}'\nexec sleep 9"));
        let pid = video.pid();
        let result = video.next_event(Duration::from_secs(2));
        kill_pid(pid);
        println!("{line}: {result:?}");
        assert!(matches!(result, Err(Error::Protocol(_))), "{line}: {result:?}");
    }
}

/// refid: 259
#[test]
fn a_held_slot_cannot_come_twice() {
    let mut video = start_fake("twice", "printf 'frame 0 1920 1080 7680 0\\nframe 0 1920 1080 7680 0.03\\n'\nexec sleep 9");
    let pid = video.pid();
    let first = video.next_event(Duration::from_secs(2));
    let second = video.next_event(Duration::from_secs(2));
    kill_pid(pid);
    println!("slot 0 twice: {first:?}, then {second:?}");
    assert!(matches!(first, Ok(Some(Event::Frame(_)))));
    assert!(matches!(second, Err(Error::Protocol(_))), "{second:?}");
}

/// refid: 260
#[test]
fn numbers_from_the_helper_are_checked() {
    let lines = ["duration nan", "duration inf", "duration -1", "position inf", "position NaN", "frame 0 16 16 64 NaN", "video_size 0 0", "video_size 4294967295 1"];
    for (index, line) in lines.iter().enumerate() {
        let mut video = start_fake(&format!("number-{index}"), &format!("echo '{line}'\nexec sleep 9"));
        let pid = video.pid();
        let result = video.next_event(Duration::from_secs(2));
        kill_pid(pid);
        println!("{line}: {result:?}");
        assert!(matches!(result, Err(Error::Protocol(_))), "{line}: {result:?}");
    }
}

/// refid: 261
#[test]
fn numbers_to_the_helper_are_checked() {
    let mut video = start_fake("numbers", "exec sleep 9");
    let pid = video.pid();
    let results =
        [video.seek(f64::NAN, Seek::Absolute), video.seek(f64::INFINITY, Seek::Relative), video.set_volume(f64::NAN), video.set_volume(-1.0)];
    let play = video.play();
    kill_pid(pid);
    println!("seek NaN, seek inf, volume NaN, volume -1: {results:?}; play afterwards: {play:?}");
    assert!(results.iter().all(Result::is_err));
    assert!(play.is_ok());
}

/// refid: 262
#[test]
fn empty_and_huge_sizes() {
    let mut video = start_fake("sizes", "exec sleep 9");
    let pid = video.pid();
    let empty = video.set_size(0, 0);
    kill_pid(pid);
    let mut options = Options::new(16, 16);
    options.max_width = u32::MAX;
    options.max_height = u32::MAX;
    options.helper = Some(fake_helper("huge", "exec sleep 1"));
    let huge = Video::start(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")), options);
    if let Ok(video) = &huge {
        kill_pid(video.pid());
    }
    println!("set_size(0, 0): {empty:?}; maximum u32::MAX: {:?}", huge.as_ref().err());
    assert!(empty.is_err_and(|error| !error.to_string().contains("larger")));
    assert!(huge.is_err());
}

/// refid: 263
#[test]
fn the_checked_helper_is_the_one_started() {
    let mut options = Options::new(16, 16);
    options.helper = Some(PathBuf::from("README.md"));
    let error = Video::start(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")), options).err().unwrap();
    let wanted = std::path::absolute("README.md").unwrap();
    println!("helper README.md: {error}");
    assert!(error.to_string().contains(&wanted.display().to_string()), "{error}");
}

/// refid: 264
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn dropped_frames_free_their_slots() {
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    let mut dropped = 0;
    let mut after = 0;
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end && after < 10 {
        if let Some(Event::Frame(frame)) = video.next_event(Duration::from_millis(100)).unwrap() {
            if dropped < 3 {
                dropped += 1;
                drop(frame);
            } else {
                after += 1;
                video.release(frame).unwrap();
            }
        }
    }
    println!("frames after dropping 3 without release: {after}");
    assert_eq!(after, 10);
}

/// refid: 265
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn the_helper_is_set_apart() {
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    while !matches!(video.next_event(Duration::from_secs(5)).unwrap(), Some(Event::Frame(_))) {}
    let pid = video.pid();
    let score = std::fs::read_to_string(format!("/proc/{pid}/oom_score_adj")).unwrap();
    let input = std::fs::read_link(format!("/proc/{pid}/fd/0")).unwrap();
    println!("helper oom_score_adj {}, stdin {}", score.trim(), input.display());
    assert_eq!(score.trim(), "1000");
    assert_eq!(input, Path::new("/dev/null"));
}

/// refid: 266
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn the_helper_ends_with_the_viewer() {
    use std::io::BufRead;
    let mut viewer = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "video::tests::robust::viewer_for_a_test", "--ignored", "--nocapture"])
        .env("PIXELVIEW_VIDEO_TEST_VIEWER", "1")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(viewer.stdout.take().unwrap()).lines();
    let pid: u32 = loop {
        let line = lines.next().unwrap().unwrap();
        if let Some(pid) = line.strip_prefix("helper ") {
            break pid.trim().parse().unwrap();
        }
    };
    let killed = Instant::now();
    viewer.kill().unwrap();
    viewer.wait().unwrap();
    let gone = loop {
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok();
        let alive = state.is_some_and(|stat| !stat[stat.rfind(')').unwrap() + 2..].starts_with('Z'));
        if !alive || killed.elapsed() > Duration::from_secs(5) {
            break !alive;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    kill_pid(pid);
    println!("viewer killed; helper gone: {gone} after {:.1} ms", killed.elapsed().as_secs_f64() * 1000.0);
    assert!(gone);
}

#[test]
#[ignore = "started by the_helper_ends_with_the_viewer"]
fn viewer_for_a_test() {
    if std::env::var_os("PIXELVIEW_VIDEO_TEST_VIEWER").is_none() {
        return;
    }
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    while !matches!(video.next_event(Duration::from_secs(5)).unwrap(), Some(Event::Frame(_))) {}
    println!("helper {}", video.pid());
    loop {
        if let Ok(Some(Event::Frame(frame))) = video.next_event(Duration::from_secs(1)) {
            let _ = video.release(frame);
        }
    }
}

/// refid: 267
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn playlists_and_directories_are_refused() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/video-list-{}.m3u", std::process::id()));
    std::fs::write(&list, format!("#EXTM3U\n{}\n", video("h264-1080p30.mp4").display())).unwrap();
    for path in [video(""), list.clone()] {
        let (frames, error) = match Video::start(&path, options(1920, 1080)) {
            Err(error) => (0, Some(error)),
            Ok(mut video) => {
                let mut frames = 0;
                let error = loop {
                    match video.next_event(Duration::from_secs(3)) {
                        Ok(Some(Event::Frame(_))) => frames += 1,
                        Ok(Some(_)) => {}
                        Ok(None) => break None,
                        Err(error) => break Some(error),
                    }
                };
                (frames, error)
            }
        };
        println!("{}: {frames} frames, error {error:?}", path.display());
        assert_eq!(frames, 0);
        assert!(error.is_some());
    }
    let _ = std::fs::remove_file(list);
}

/// refid: 268
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn video_size_is_never_mixed() {
    let mut video = Video::start(&video("h264-resize.ts"), options(1920, 1080)).unwrap();
    let (_, events) = collect(&mut video, Duration::from_secs(3), |event| matches!(event, Event::EndOfFile));
    let sizes: Vec<(u32, u32)> =
        events.iter().filter_map(|event| if let Event::VideoSize { width, height } = event { Some((*width, *height)) } else { None }).collect();
    println!("video sizes: {sizes:?}");
    assert!(sizes.iter().all(|size| [(1920, 1080), (1280, 720)].contains(size)), "{sizes:?}");
    assert!(sizes.contains(&(1280, 720)));
}

/// refid: 269
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn a_broken_video_track_gives_an_error() {
    let mut video = Video::start(&video("h264-broken.mp4"), options(1920, 1080)).unwrap();
    let started = Instant::now();
    let error = first_error(&mut video, Duration::from_secs(8));
    println!("broken video track: {error:?} after {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    assert!(matches!(error, Some(Error::Helper(_))), "{error:?}");
}

/// refid: 270
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn frame_times_follow_seeks_and_steps() {
    let references = References::load("h264-1080p30.rgb");
    let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
    collect(&mut video, Duration::from_secs(1), |_| false);
    video.pause().unwrap();
    collect(&mut video, Duration::from_secs(1), |event| matches!(event, Event::Paused(true)));
    let mut wrong = Vec::new();
    let mut checked = 0;
    for target in [5.0, 2.0, 8.5, 0.5, 6.25, 3.0, 9.0, 1.0] {
        video.seek(target, Seek::Absolute).unwrap();
        for step in 0..3 {
            if step > 0 {
                video.step_forward().unwrap();
            }
            let end = Instant::now() + Duration::from_millis(600);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                if let Some(Event::Frame(frame)) = video.next_event(left).unwrap() {
                    let shown = references.nearest(&thumbnail(video.pixels(&frame), frame.stride)) as i64;
                    let named = (frame.time * FPS).round() as i64;
                    checked += 1;
                    if shown != named {
                        wrong.push((target, step, shown, named));
                    }
                }
            }
        }
    }
    println!("frames after seeks and steps: {checked}, time not matching the picture (target, step, shown, named): {wrong:?}");
    assert!(checked >= 24);
    assert!(wrong.is_empty());
}

/// refid: 271
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn a_pause_is_confirmed_once_commands_stop() {
    for kind in ["size", "seek", "step"] {
        let mut video = Video::start(&video("h264-1080p30.mp4"), options(1920, 1080)).unwrap();
        collect(&mut video, Duration::from_secs(1), |_| false);
        video.pause().unwrap();
        let paused = Instant::now();
        let mut during = Vec::new();
        let mut sent = 0;
        while paused.elapsed() < Duration::from_secs(3) {
            match (kind, sent % 2) {
                ("size", 0) => video.set_size(960, 540).unwrap(),
                ("size", _) => video.set_size(1920, 1080).unwrap(),
                ("step", _) => video.step_forward().unwrap(),
                (_, 0) => video.seek(2.0, Seek::Absolute).unwrap(),
                _ => video.seek(3.0, Seek::Absolute).unwrap(),
            }
            sent += 1;
            let next = Instant::now() + Duration::from_millis(10);
            while let Some(left) = next.checked_duration_since(Instant::now()) {
                if let Some(Event::Paused(state)) = video.next_event(left).unwrap() {
                    during.push(state);
                }
            }
        }
        let stopped = Instant::now();
        let mut after = None;
        let mut last_frame = None;
        while after.is_none() && stopped.elapsed() < Duration::from_secs(15) {
            match video.next_event(Duration::from_millis(100)).unwrap() {
                Some(Event::Paused(true)) => after = Some(stopped.elapsed()),
                Some(Event::Frame(_)) => last_frame = Some(stopped.elapsed()),
                _ => {}
            }
        }
        println!("  last frame after the commands: {last_frame:?}");
        let confirmations = during.iter().filter(|&&state| state).count();
        println!(
            "{kind} every 10 ms for 3 s after pause ({sent} commands): {confirmations} of {} pause events while they came said paused; after the last, paused confirmed after {after:?}",
            during.len()
        );
        let quiet = last_frame.unwrap_or(Duration::ZERO);
        assert!(during.last() == Some(&true) || after.is_some_and(|after| after - quiet < Duration::from_secs(1)), "{kind}: {after:?}");
    }
}

/// refid: 272
#[test]
#[ignore = "needs tests/make_videos.sh and the helper"]
fn the_helper_ends_cleanly_while_commands_come() {
    use crate::video::{SLOTS, protocol, shm};
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    let lines = ["stats\n", "volume 40\n", "seek 0.1 relative\n", "release 0\n", "size 160 90\n", "pause\n", "play\n", "release 1\n", "size 320 180\n", "mute yes\n", "release 2\n"];
    let mut outcomes = std::collections::BTreeMap::<String, u32>::new();
    for round in 0..120usize {
        let slot_bytes = protocol::slot_bytes(320, 180).unwrap();
        let memory = shm::create(slot_bytes * SLOTS).unwrap();
        let (input, output) = shm::command_pipe().unwrap();
        let (memory_fd, command_fd) = (memory.as_raw_fd(), input.as_raw_fd());
        let mut command = std::process::Command::new(helper());
        command
            .args(["--shm-fd", &memory_fd.to_string(), "--command-fd", &command_fd.to_string()])
            .args(["--slots", &SLOTS.to_string(), "--slot-bytes", &slot_bytes.to_string(), "--size", "320x180", "--ao", "null", "--"])
            .arg(video("h264-1080p30.mp4"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        unsafe {
            command.pre_exec(move || {
                shm::keep_open_on_exec(memory_fd)?;
                shm::keep_open_on_exec(command_fd)
            })
        };
        let mut child = command.spawn().unwrap();
        drop(memory);
        drop(input);
        let mut stdout = child.stdout.take().unwrap();
        let drain = std::thread::spawn(move || std::io::copy(&mut stdout, &mut std::io::sink()));
        let mut writer = std::fs::File::from(output);
        let quit_after = round * 7 % 400;
        let by_quit = round % 2 == 0;
        for index in 0..quit_after + 200 {
            let line = if index == quit_after && by_quit { "quit\n" } else { lines[index % lines.len()] };
            if index == quit_after && !by_quit {
                break;
            }
            match writer.write_all(line.as_bytes()) {
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(1)),
                Err(_) => break,
                Ok(()) => {}
            }
        }
        drop(writer);
        let end = Instant::now() + Duration::from_secs(5);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let _ = drain.join();
        let outcome = match status {
            None => "hung".to_string(),
            Some(status) => match (status.code(), status.signal()) {
                (Some(code), _) => format!("exit {code}"),
                (_, Some(signal)) => format!("signal {signal}"),
                _ => "unknown".to_string(),
            },
        };
        *outcomes.entry(outcome).or_default() += 1;
    }
    println!("helper ends after quit or a closed pipe under commands, 120 rounds: {outcomes:?}");
    assert_eq!(outcomes.keys().collect::<Vec<_>>(), vec!["exit 0"]);
}
