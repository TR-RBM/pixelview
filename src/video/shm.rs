//! refid: 189

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

unsafe extern "C" {
    fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
    fn ftruncate(fd: c_int, length: i64) -> c_int;
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
    fn mmap(address: *mut c_void, length: usize, protection: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> c_int;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
}

const MFD_CLOEXEC: c_uint = 1;
const MFD_ALLOW_SEALING: c_uint = 2;
const F_SETFD: c_int = 2;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const O_NONBLOCK: c_int = 0o4000;
const O_CLOEXEC: c_int = 0o2000000;
const F_DUPFD_CLOEXEC: c_int = 1030;
const F_ADD_SEALS: c_int = 1033;
const F_SEAL_SEAL: c_int = 1;
const F_SEAL_SHRINK: c_int = 2;
const F_SEAL_GROW: c_int = 4;
const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const MAP_SHARED: c_int = 1;

fn check(result: c_int) -> io::Result<c_int> {
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) }
}

/// refid: 190
pub fn create(length: usize) -> io::Result<OwnedFd> {
    let fd = check(unsafe { memfd_create(c"pixelview-video".as_ptr(), MFD_CLOEXEC | MFD_ALLOW_SEALING) })?;
    let file = above_standard(unsafe { OwnedFd::from_raw_fd(fd) })?;
    check(unsafe { ftruncate(file.as_raw_fd(), length as i64) })?;
    check(unsafe { fcntl(file.as_raw_fd(), F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL) })?;
    Ok(file)
}

/// refid: 248
fn above_standard(fd: OwnedFd) -> io::Result<OwnedFd> {
    if fd.as_raw_fd() >= 3 {
        return Ok(fd);
    }
    let moved = check(unsafe { fcntl(fd.as_raw_fd(), F_DUPFD_CLOEXEC, 3) })?;
    Ok(unsafe { OwnedFd::from_raw_fd(moved) })
}

/// refid: 249
pub fn command_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds: [c_int; 2] = [-1; 2];
    check(unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC) })?;
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    let (read, write) = (above_standard(read)?, above_standard(write)?);
    let flags = check(unsafe { fcntl(write.as_raw_fd(), F_GETFL) })?;
    check(unsafe { fcntl(write.as_raw_fd(), F_SETFL, flags | O_NONBLOCK) })?;
    Ok((read, write))
}

/// refid: 191
pub fn keep_open_on_exec(fd: RawFd) -> io::Result<()> {
    check(unsafe { fcntl(fd, F_SETFD, 0) }).map(|_| ())
}

pub struct Mapping {
    address: *mut u8,
    length: usize,
}

// refid: 192
unsafe impl Send for Mapping {}

impl Mapping {
    pub fn new(fd: RawFd, length: usize, writable: bool) -> io::Result<Mapping> {
        let protection = if writable { PROT_READ | PROT_WRITE } else { PROT_READ };
        let address = unsafe { mmap(std::ptr::null_mut(), length, protection, MAP_SHARED, fd, 0) };
        if address as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(Mapping { address: address.cast(), length })
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn as_ptr(&self) -> *mut u8 {
        self.address
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe { munmap(self.address.cast(), self.length) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_sealed() {
        let file = create(2 * 4096).unwrap();
        assert!(file.as_raw_fd() >= 3);
        let shrink = unsafe { ftruncate(file.as_raw_fd(), 4096) };
        assert_eq!(shrink, -1, "a helper could shrink the memory under the viewer");
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(1));
        let grow = unsafe { ftruncate(file.as_raw_fd(), 3 * 4096) };
        assert_eq!(grow, -1);
    }

    #[test]
    fn both_mappings_see_the_same_bytes() {
        let file = create(4096).unwrap();
        let writer = Mapping::new(file.as_raw_fd(), 4096, true).unwrap();
        let reader = Mapping::new(file.as_raw_fd(), 4096, false).unwrap();
        unsafe { writer.as_ptr().add(100).write(42) };
        assert_eq!(unsafe { reader.as_ptr().add(100).read() }, 42);
        assert_eq!(reader.len(), 4096);
    }
}
