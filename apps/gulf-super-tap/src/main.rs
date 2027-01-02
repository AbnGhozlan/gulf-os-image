//! Lightweight pure-Rust evdev listener that toggles `gulf-shell`'s All-Apps Grid (`SIGUSR1`)
//! when `Super` (Left or Right Meta) is tapped alone without pressing any other key or button.
//!
//! - Zero third-party dependencies, ~1 MB RSS, 0% idle CPU via `poll(2)`.
//! - Opens `/dev/input/event*` strictly read-only without `EVIOCGRAB`, preserving all
//!   compositor `Mod+...` chords and `Super+Click` window drags.

use std::ffi::CString;
use std::fs;
use std::mem::size_of;
use std::time::{Duration, Instant};

const EV_KEY: u16 = 1;
const KEY_LEFTMETA: u16 = 125;
const KEY_RIGHTMETA: u16 = 126;
const BTN_LEFT: u16 = 272;
const BTN_RIGHT: u16 = 273;
const MAX_TAP_MS: u64 = 450;

const SIGUSR1: i32 = 10;
const O_RDONLY: i32 = 0;
const O_NONBLOCK: i32 = 0o4000;
const O_CLOEXEC: i32 = 0o2000000;
const POLLIN: i16 = 0x0001;
const POLLERR: i16 = 0x0008;
const POLLHUP: i16 = 0x0010;
const POLLNVAL: i16 = 0x0020;

// Linux `_IOC(_IOC_READ, 'E', 0x20 + ev, size)`
const EVIOCGBIT_0_4: u64 = (2u64 << 30) | ((4u64) << 16) | ((b'E' as u64) << 8) | 0x20;
const EVIOCGBIT_KEY_96: u64 = (2u64 << 30) | ((96u64) << 16) | ((b'E' as u64) << 8) | 0x21;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TimeVal {
    tv_sec: i64,
    tv_usec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InputEvent {
    time: TimeVal,
    type_: u16,
    code: u16,
    value: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn open(path: *const i8, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
    fn ioctl(fd: i32, request: u64, ...) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout_ms: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Chord-preserving state machine for detecting a standalone `Super` key tap.
#[derive(Debug, Default)]
pub struct SuperTapDetector {
    active_super_code: Option<u16>,
    pressed_at: Option<Duration>,
    clean: bool,
    other_keys_down: usize,
}

impl SuperTapDetector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes an `EV_KEY` event at monotonic timestamp `now`.
    /// Returns `true` strictly when a standalone `Super` tap completes on release.
    pub fn on_event(&mut self, ev_type: u16, code: u16, value: i32, now: Duration) -> bool {
        if ev_type != EV_KEY {
            return false;
        }

        let is_super = code == KEY_LEFTMETA || code == KEY_RIGHTMETA;

        if is_super {
            match value {
                // Press
                1 => {
                    if self.other_keys_down == 0 && self.active_super_code.is_none() {
                        self.active_super_code = Some(code);
                        self.pressed_at = Some(now);
                        self.clean = true;
                    } else {
                        self.clean = false;
                    }
                    false
                }
                // Release
                0 => {
                    let trigger = self.clean
                        && self.active_super_code == Some(code)
                        && self
                            .pressed_at
                            .is_some_and(|t| now.saturating_sub(t) <= Duration::from_millis(MAX_TAP_MS));
                    self.active_super_code = None;
                    self.pressed_at = None;
                    self.clean = false;
                    trigger
                }
                // Repeat (2) or unknown
                _ => false,
            }
        } else {
            match value {
                1 => {
                    self.other_keys_down = self.other_keys_down.saturating_add(1);
                    self.clean = false;
                }
                0 => {
                    self.other_keys_down = self.other_keys_down.saturating_sub(1);
                    self.clean = false;
                }
                _ => {
                    self.clean = false;
                }
            }
            false
        }
    }
}

pub fn parse_proc_stat_state(stat_line: &str) -> Option<char> {
    let (_, after_comm) = stat_line.rsplit_once(')')?;
    after_comm.chars().find(|c| !c.is_whitespace())
}

pub fn is_live_proc_state(state: char) -> bool {
    !matches!(state, 'Z' | 'X' | 'x')
}

fn find_live_pids(comm_name: &str) -> Vec<i32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        let dir = entry.path();
        let Ok(comm) = fs::read_to_string(dir.join("comm")) else {
            continue;
        };
        if comm.trim() != comm_name {
            continue;
        }
        let Ok(stat) = fs::read_to_string(dir.join("stat")) else {
            continue;
        };
        if parse_proc_stat_state(&stat).is_some_and(is_live_proc_state) {
            pids.push(pid);
        }
    }
    pids
}

fn signal_gulf_shell_toggle_launcher() {
    // Do not toggle the launcher behind a locked screen.
    if !find_live_pids("swaylock").is_empty() {
        return;
    }
    for pid in find_live_pids("gulf-shell") {
        unsafe {
            kill(pid, SIGUSR1);
        }
    }
}

fn test_bit(bits: &[u8], bit: u16) -> bool {
    let idx = (bit / 8) as usize;
    let mask = 1u8 << (bit % 8);
    bits.get(idx).is_some_and(|b| (*b & mask) != 0)
}

fn open_input_devices() -> Vec<i32> {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut fds = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !name.starts_with("event") {
            continue;
        }
        let path_str = format!("/dev/input/{}", name);
        let Ok(cpath) = CString::new(path_str) else {
            continue;
        };
        let fd = unsafe { open(cpath.as_ptr(), O_RDONLY | O_NONBLOCK | O_CLOEXEC) };
        if fd < 0 {
            continue;
        }

        let mut ev_bits = [0u8; 4];
        let mut key_bits = [0u8; 96];
        let ev_ok = unsafe { ioctl(fd, EVIOCGBIT_0_4, ev_bits.as_mut_ptr()) } >= 0;
        let has_ev_key = ev_ok && test_bit(&ev_bits, EV_KEY);
        let key_ok = has_ev_key
            && unsafe { ioctl(fd, EVIOCGBIT_KEY_96, key_bits.as_mut_ptr()) } >= 0;

        let is_keyboard =
            key_ok && (test_bit(&key_bits, KEY_LEFTMETA) || test_bit(&key_bits, KEY_RIGHTMETA));
        let is_pointer = key_ok && (test_bit(&key_bits, BTN_LEFT) || test_bit(&key_bits, BTN_RIGHT));

        if is_keyboard || is_pointer {
            fds.push(fd);
        } else {
            unsafe {
                close(fd);
            }
        }
    }
    fds
}

fn close_all(fds: &mut Vec<i32>) {
    for fd in fds.drain(..) {
        unsafe {
            close(fd);
        }
    }
}

fn main() {
    let origin = Instant::now();
    let mut detector = SuperTapDetector::new();

    loop {
        let mut fds = open_input_devices();
        if fds.is_empty() {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }

        let mut poll_fds: Vec<PollFd> = fds
            .iter()
            .map(|&fd| PollFd {
                fd,
                events: POLLIN,
                revents: 0,
            })
            .collect();

        let mut needs_rescan = false;
        while !needs_rescan {
            let ret = unsafe { poll(poll_fds.as_mut_ptr(), poll_fds.len(), 5000) };
            if ret < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if ret == 0 {
                // Periodically rescan for hotplugged keyboards/pointers.
                break;
            }

            let now = origin.elapsed();
            for pfd in &mut poll_fds {
                if (pfd.revents & (POLLERR | POLLHUP | POLLNVAL)) != 0 {
                    needs_rescan = true;
                    continue;
                }
                if (pfd.revents & POLLIN) == 0 {
                    continue;
                }
                loop {
                    let mut ev = InputEvent::default();
                    let n = unsafe {
                        read(
                            pfd.fd,
                            (&mut ev as *mut InputEvent).cast(),
                            size_of::<InputEvent>(),
                        )
                    };
                    if n == size_of::<InputEvent>() as isize {
                        if detector.on_event(ev.type_, ev.code, ev.value, now) {
                            signal_gulf_shell_toggle_launcher();
                        }
                    } else if n < 0 {
                        let err = std::io::Error::last_os_error();
                        if err.kind() == std::io::ErrorKind::WouldBlock {
                            break;
                        }
                        needs_rescan = true;
                        break;
                    } else {
                        break;
                    }
                }
            }
        }

        close_all(&mut fds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_SPACE: u16 = 57;
    const KEY_Q: u16 = 16;

    #[test]
    fn clean_super_tap_triggers_on_release() {
        let mut d = SuperTapDetector::new();
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(100)));
        assert!(d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(220)));

        assert!(!d.on_event(EV_KEY, KEY_RIGHTMETA, 1, Duration::from_millis(500)));
        assert!(d.on_event(EV_KEY, KEY_RIGHTMETA, 0, Duration::from_millis(620)));
    }

    #[test]
    fn chords_and_mouse_drags_never_trigger() {
        let mut d = SuperTapDetector::new();

        // Mod+Space
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(0)));
        assert!(!d.on_event(EV_KEY, KEY_SPACE, 1, Duration::from_millis(50)));
        assert!(!d.on_event(EV_KEY, KEY_SPACE, 0, Duration::from_millis(100)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(150)));

        // Mod+Q overlapping release order (Super released first)
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(300)));
        assert!(!d.on_event(EV_KEY, KEY_Q, 1, Duration::from_millis(340)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(380)));
        assert!(!d.on_event(EV_KEY, KEY_Q, 0, Duration::from_millis(420)));

        // Super+Click drag
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(600)));
        assert!(!d.on_event(EV_KEY, BTN_LEFT, 1, Duration::from_millis(640)));
        assert!(!d.on_event(EV_KEY, BTN_LEFT, 0, Duration::from_millis(740)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(780)));

        // Held longer than MAX_TAP_MS
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(1000)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(1600)));

        // Another key already held down before Super
        assert!(!d.on_event(EV_KEY, KEY_Q, 1, Duration::from_millis(2000)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(2050)));
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(2100)));
        assert!(!d.on_event(EV_KEY, KEY_Q, 0, Duration::from_millis(2150)));

        // Next clean tap works properly
        assert!(!d.on_event(EV_KEY, KEY_LEFTMETA, 1, Duration::from_millis(2400)));
        assert!(d.on_event(EV_KEY, KEY_LEFTMETA, 0, Duration::from_millis(2500)));
    }

    #[test]
    fn parses_proc_stat_ignoring_zombies() {
        assert_eq!(
            parse_proc_stat_state("100 (gulf-shell) Z 1 100 100 0 -1 0"),
            Some('Z')
        );
        assert!(!is_live_proc_state('Z'));
        assert_eq!(
            parse_proc_stat_state("101 (gulf-shell) S 1 101 101 0 -1 0"),
            Some('S')
        );
        assert!(is_live_proc_state('S'));
    }
}
