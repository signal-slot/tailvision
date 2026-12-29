//! A minimal V4L2 capture layer: just the handful of ioctls needed to grab a
//! frame with memory-mapped buffers, plus [`m2m`] for hardware encoders
//! (multi-planar OUTPUT/CAPTURE queues). Hand-written so the crate
//! cross-compiles without libclang/bindgen.
//!
//! Struct layouts follow `linux/videodev2.h`. They only have to be right for
//! little-endian 32-bit ARM (EABI) and x86_64, which is what we build for;
//! the size assertions below guard the ioctl numbers, which encode sizeof.

use std::ffi::CStr;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::unix::io::AsRawFd;
use std::ptr;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FourCC(pub [u8; 4]);

impl FourCC {
    pub const fn code(self) -> u32 {
        u32::from_le_bytes(self.0)
    }
}

impl fmt::Display for FourCC {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &b in &self.0 {
            f.write_str(if b.is_ascii_graphic() {
                std::str::from_utf8(std::slice::from_ref(&b)).unwrap()
            } else {
                "?"
            })?;
        }
        Ok(())
    }
}

impl fmt::Debug for FourCC {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FourCC({self})")
    }
}

const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const FRMSIZE_TYPE_DISCRETE: u32 = 1;

#[repr(C)]
struct FmtDesc {
    index: u32,
    typ: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrmSizeDiscrete {
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrmSizeStepwise {
    min_width: u32,
    max_width: u32,
    step_width: u32,
    min_height: u32,
    max_height: u32,
    step_height: u32,
}

#[repr(C)]
union FrmSizeUnion {
    discrete: FrmSizeDiscrete,
    stepwise: FrmSizeStepwise,
}

#[repr(C)]
struct FrmSizeEnum {
    index: u32,
    pixel_format: u32,
    typ: u32,
    size: FrmSizeUnion,
    reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PixFormat {
    pub width: u32,
    pub height: u32,
    pub pixelformat: u32,
    pub field: u32,
    pub bytesperline: u32,
    pub sizeimage: u32,
    pub colorspace: u32,
    pub private: u32,
    pub flags: u32,
    pub ycbcr_enc: u32,
    pub quantization: u32,
    pub xfer_func: u32,
}

#[repr(C)]
union FormatUnion {
    pix: PixFormat,
    raw_data: [u8; 200],
    /// `v4l2_window` holds pointers, so the union is pointer-aligned.
    _align: usize,
}

#[repr(C)]
struct Format {
    typ: u32,
    fmt: FormatUnion,
}

#[repr(C)]
struct RequestBuffers {
    count: u32,
    typ: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Timecode {
    typ: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
union BufferM {
    offset: u32,
    userptr: usize,
    fd: i32,
}

#[repr(C)]
struct Buffer {
    index: u32,
    typ: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    /// Two `long`s: 16 bytes on LP64 (riscv64, x86_64), where this is the
    /// one and only `v4l2_buffer` (88 bytes). On 32-bit ARM it is 8 bytes,
    /// and that is a deliberate choice, not "whatever libc's time_t is":
    /// musl 1.2 has a 64-bit `time_t` there, so the uapi header compiled in
    /// userspace would give a 16-byte timeval and an 80-byte struct
    /// (`VIDIOC_QBUF` 0xc050560f). This is instead the kernel's old time32
    /// `v4l2_buffer` (68 bytes, `VIDIOC_QBUF` 0xc044560f). A 32-bit kernel
    /// serves it only with CONFIG_COMPAT_32BIT_TIME; a 64-bit kernel serves
    /// it through its compat32 path. We never read the timestamp; code that
    /// starts to must read it as two 32-bit values. Pinned by the test
    /// `buffer_is_the_time32_layout_on_32_bit_and_lp64_elsewhere`.
    timestamp: [libc::c_long; 2],
    timecode: Timecode,
    sequence: u32,
    memory: u32,
    m: BufferM,
    length: u32,
    reserved2: u32,
    request_fd: i32,
}

const _: () = {
    assert!(size_of::<FmtDesc>() == 64);
    assert!(size_of::<FrmSizeEnum>() == 44);
    assert!(size_of::<PixFormat>() == 48);
    assert!(size_of::<Format>() == 4 + size_of::<usize>().saturating_sub(4) + 200);
    assert!(size_of::<RequestBuffers>() == 20);
    assert!(size_of::<Buffer>() == if size_of::<usize>() == 8 { 88 } else { 68 });
};

// Field offsets from `linux/videodev2.h`. The sizes above only fix the ioctl
// numbers; these fix where the kernel reads and writes each field, and they
// are checked by every build, so the cross builds check their own target.
const _: () = {
    use std::mem::offset_of;
    let lp64 = size_of::<usize>() == 8;
    assert!(offset_of!(FmtDesc, description) == 12);
    assert!(offset_of!(FmtDesc, pixelformat) == 44);
    assert!(offset_of!(FrmSizeEnum, typ) == 8);
    assert!(offset_of!(FrmSizeEnum, size) == 12);
    assert!(offset_of!(FrmSizeEnum, reserved) == 36);
    assert!(offset_of!(Format, fmt) == if lp64 { 8 } else { 4 });
    assert!(offset_of!(RequestBuffers, flags) == 16);
    assert!(offset_of!(Buffer, timestamp) == if lp64 { 24 } else { 20 });
    assert!(offset_of!(Buffer, timecode) == if lp64 { 40 } else { 28 });
    assert!(offset_of!(Buffer, sequence) == if lp64 { 56 } else { 44 });
    assert!(offset_of!(Buffer, memory) == if lp64 { 60 } else { 48 });
    assert!(offset_of!(Buffer, m) == if lp64 { 64 } else { 52 });
    assert!(offset_of!(Buffer, length) == if lp64 { 72 } else { 56 });
    assert!(offset_of!(Buffer, request_fd) == if lp64 { 80 } else { 64 });
};

const fn ioc(dir: u32, nr: u32, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | (b'V' as u32) << 8 | nr
}
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;
const fn iow(nr: u32, size: usize) -> u32 {
    ioc(IOC_WRITE, nr, size)
}
const fn iowr(nr: u32, size: usize) -> u32 {
    ioc(IOC_READ | IOC_WRITE, nr, size)
}

const VIDIOC_ENUM_FMT: u32 = iowr(2, size_of::<FmtDesc>());
const VIDIOC_S_FMT: u32 = iowr(5, size_of::<Format>());
const VIDIOC_REQBUFS: u32 = iowr(8, size_of::<RequestBuffers>());
const VIDIOC_QUERYBUF: u32 = iowr(9, size_of::<Buffer>());
const VIDIOC_QBUF: u32 = iowr(15, size_of::<Buffer>());
const VIDIOC_DQBUF: u32 = iowr(17, size_of::<Buffer>());
const VIDIOC_STREAMON: u32 = iow(18, size_of::<i32>());
const VIDIOC_STREAMOFF: u32 = iow(19, size_of::<i32>());
const VIDIOC_ENUM_FRAMESIZES: u32 = iowr(74, size_of::<FrmSizeEnum>());

/// The argument size an `_IOC` request number encodes (bits 16-29).
const fn ioc_size(req: u32) -> usize {
    ((req >> 16) & 0x3fff) as usize
}

/// Issues an ioctl, retrying on EINTR.
///
/// `T` must be the struct the kernel reads and writes for `req`. Every
/// request number here encodes `sizeof` of its argument, so a debug build
/// checks that `T` has exactly that size: a wrong struct passed with a right
/// number fails the first test that issues it instead of letting the kernel
/// read the wrong bytes. (It cannot catch two different structs of the
/// same size; the `offset_of!` blocks pin the layouts for that.)
unsafe fn xioctl<T>(fd: i32, req: u32, arg: *mut T) -> io::Result<()> {
    debug_assert_eq!(
        ioc_size(req),
        size_of::<T>(),
        "ioctl {req:#x} encodes a {}-byte argument, but a {}-byte {} was passed",
        ioc_size(req),
        size_of::<T>(),
        std::any::type_name::<T>()
    );
    loop {
        // SAFETY: the caller passes a pointer to a properly sized struct for `req`.
        #[cfg(not(test))]
        let r = unsafe { libc::ioctl(fd, req as _, arg) };
        // In tests the FakeKernel answers for its own fd (see `m2m::fake`).
        // SAFETY: as above, for the fake and for the real ioctl alike.
        #[cfg(test)]
        let r = match unsafe { m2m::fake::ioctl(fd, req, arg.cast()) } {
            Some(r) => r,
            None => unsafe { libc::ioctl(fd, req as _, arg) },
        };
        if r >= 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::EINTR) {
            return Err(err);
        }
    }
}

pub struct FormatDescription {
    pub fourcc: FourCC,
    pub description: String,
}

/// What the driver wrote into a `v4l2_fmtdesc`. The description is a C string
/// in a fixed 32-byte field; one that fills the field with no NUL is taken
/// whole instead of being dropped.
fn format_description(desc: &FmtDesc) -> FormatDescription {
    let text = match CStr::from_bytes_until_nul(&desc.description) {
        Ok(s) => s.to_bytes(),
        Err(_) => &desc.description[..],
    };
    FormatDescription {
        fourcc: FourCC(desc.pixelformat.to_le_bytes()),
        description: String::from_utf8_lossy(text).into_owned(),
    }
}

/// The size one `v4l2_frmsizeenum` entry stands for, and whether enumeration
/// goes on: a discrete entry is one of several, a stepwise or continuous
/// range is the only entry and is reported by its maximum.
fn frame_size(fs: &FrmSizeEnum) -> ((u32, u32), bool) {
    // SAFETY: both union members are plain u32s, so either read is defined;
    // the driver filled whichever one `typ` names.
    unsafe {
        if fs.typ == FRMSIZE_TYPE_DISCRETE {
            ((fs.size.discrete.width, fs.size.discrete.height), true)
        } else {
            (
                (fs.size.stepwise.max_width, fs.size.stepwise.max_height),
                false,
            )
        }
    }
}

/// The `v4l2_format` that asks for a capture format; everything but the size
/// and the pixel format is left zero for the driver to fill.
fn capture_format(width: u32, height: u32, fourcc: FourCC) -> Format {
    // SAFETY: all-zero is a valid Format.
    let mut f: Format = unsafe { zeroed() };
    f.typ = BUF_TYPE_VIDEO_CAPTURE;
    f.fmt.pix = PixFormat {
        width,
        height,
        pixelformat: fourcc.code(),
        ..Default::default()
    };
    f
}

/// A `v4l2_requestbuffers` for `count` memory-mapped capture buffers
/// (0 releases them).
fn request_buffers(count: u32) -> RequestBuffers {
    RequestBuffers {
        count,
        typ: BUF_TYPE_VIDEO_CAPTURE,
        memory: MEMORY_MMAP,
        capabilities: 0,
        flags: 0,
        reserved: [0; 3],
    }
}

/// poll(2)'s timeout in whole milliseconds, saturating at its `int` limit.
fn poll_timeout_ms(timeout: Duration) -> i32 {
    i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX)
}

/// The poll(2) timeout for the next try before `deadline`, or `None` once the
/// deadline has passed. A remainder below 1 ms rounds down to 0 like
/// [`poll_timeout_ms`]: poll then checks once without blocking and a 0 result
/// ends the wait as a timeout, so this never spins.
fn remaining_poll_ms(deadline: Instant, now: Instant) -> Option<i32> {
    if now >= deadline {
        return None;
    }
    Some(poll_timeout_ms(deadline - now))
}

/// What a `poll` of a capture fd for `POLLIN` reported in `revents`:
/// `Ok(true)` if a buffer can be dequeued, `Ok(false)` if nothing we asked
/// for is set (poll again), an error if the device reported a fault.
///
/// `POLLIN` wins over `POLLERR`/`POLLHUP` when both are set: a finished
/// buffer is waiting, dequeuing it is safe, and if the device really is
/// gone `DQBUF` says so with its own error. Only an error bit *without*
/// `POLLIN` is reported here, because then `DQBUF` has nothing to return and
/// on a blocking fd could wait forever. `POLLNVAL` (fd not open) always
/// fails: no ioctl on that fd can succeed.
fn readable_from_revents(revents: i16) -> io::Result<bool> {
    if revents & libc::POLLNVAL != 0 {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "video device fd is not open (POLLNVAL)",
        ));
    }
    if revents & libc::POLLIN != 0 {
        return Ok(true);
    }
    if revents & libc::POLLHUP != 0 {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "video device gone (POLLHUP)",
        ));
    }
    if revents & libc::POLLERR != 0 {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "video device reported an error (POLLERR)",
        ));
    }
    Ok(false)
}

/// Waits until `fd` is readable, for at most `timeout` in total.
///
/// The deadline is fixed once, so a signal that interrupts poll (EINTR)
/// does not restart the full timeout: each retry gets only what is left.
/// Error bits in `revents` are reported as described at
/// [`readable_from_revents`], not taken as "readable".
fn wait_readable(fd: i32, timeout: Duration) -> io::Result<()> {
    let start = Instant::now();
    // A timeout too large for Instant waits as long as poll can.
    let deadline = start.checked_add(timeout);
    let mut ms = poll_timeout_ms(timeout);
    loop {
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: pfd is a valid pollfd array of length 1.
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r == 0 {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "timed out waiting for a frame",
            ));
        }
        if r > 0 {
            if readable_from_revents(pfd.revents)? {
                return Ok(());
            }
        } else {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINTR) {
                return Err(err);
            }
        }
        if let Some(deadline) = deadline {
            ms = remaining_poll_ms(deadline, Instant::now()).ok_or_else(|| {
                io::Error::new(io::ErrorKind::TimedOut, "timed out waiting for a frame")
            })?;
        }
    }
}

/// Most entries an enumeration ioctl is asked for. Real devices list a few
/// dozen formats or frame sizes at most; this only stops a driver (or a stub)
/// that never answers `EINVAL`.
const ENUM_LIMIT: u32 = 256;

/// Runs an index-based enumeration: `f(index)` gives `Some(entry)` or `None`
/// at the end of the list. It is called for 0, 1, 2, ... and stops at `None`,
/// at the first error, or after [`ENUM_LIMIT`] entries. Reaching the limit
/// returns what was found rather than an error: the first 256 entries of a
/// list that does not end are still real entries, and a caller choosing a
/// format is better served by them than by failing outright.
fn enumerate<T>(mut f: impl FnMut(u32) -> io::Result<Option<T>>) -> io::Result<Vec<T>> {
    let mut out = Vec::new();
    for index in 0..ENUM_LIMIT {
        match f(index)? {
            Some(entry) => out.push(entry),
            None => break,
        }
    }
    Ok(out)
}

/// Hands a dequeued buffer back to the driver exactly once: explicitly
/// through [`RequeueGuard::requeue`], which returns the result, or from
/// `Drop` (result ignored) if the frame's consumer panicked or an early
/// return skipped the explicit call. Without it a panic in the consumer
/// would lose the buffer to the queue for the life of the stream.
struct RequeueGuard<F: FnOnce() -> R, R> {
    requeue: Option<F>,
}

impl<F: FnOnce() -> R, R> RequeueGuard<F, R> {
    fn new(requeue: F) -> Self {
        Self {
            requeue: Some(requeue),
        }
    }

    /// Requeues now and returns the result; `Drop` then does nothing.
    fn requeue(mut self) -> R {
        let requeue = self.requeue.take().expect("requeue runs once");
        requeue()
    }
}

impl<F: FnOnce() -> R, R> Drop for RequeueGuard<F, R> {
    fn drop(&mut self) {
        if let Some(requeue) = self.requeue.take() {
            let _ = requeue();
        }
    }
}

pub struct Device {
    file: File,
}

impl Device {
    pub fn open(path: &str) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self { file })
    }

    fn fd(&self) -> i32 {
        self.file.as_raw_fd()
    }

    pub fn enum_formats(&self) -> io::Result<Vec<FormatDescription>> {
        enumerate(|index| {
            // SAFETY: all-zero is a valid FmtDesc.
            let mut desc: FmtDesc = unsafe { zeroed() };
            desc.index = index;
            desc.typ = BUF_TYPE_VIDEO_CAPTURE;
            // SAFETY: desc matches the ioctl's argument type.
            match unsafe { xioctl(self.fd(), VIDIOC_ENUM_FMT, &mut desc) } {
                Ok(()) => Ok(Some(format_description(&desc))),
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => Ok(None),
                Err(e) => Err(e),
            }
        })
    }

    /// Discrete frame sizes for a pixel format. Stepwise/continuous ranges are
    /// reported by their maximum.
    pub fn enum_framesizes(&self, fourcc: FourCC) -> io::Result<Vec<(u32, u32)>> {
        // A stepwise/continuous entry is the only one: stop after it without
        // asking the driver for index 1.
        let mut more = true;
        enumerate(|index| {
            if !more {
                return Ok(None);
            }
            // SAFETY: all-zero is a valid FrmSizeEnum.
            let mut fs: FrmSizeEnum = unsafe { zeroed() };
            fs.index = index;
            fs.pixel_format = fourcc.code();
            // SAFETY: fs matches the ioctl's argument type.
            match unsafe { xioctl(self.fd(), VIDIOC_ENUM_FRAMESIZES, &mut fs) } {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => return Ok(None),
                Err(e) => return Err(e),
            }
            let (size, discrete) = frame_size(&fs);
            more = discrete;
            Ok(Some(size))
        })
    }

    /// Requests a capture format and returns what the driver actually chose.
    pub fn set_format(&self, width: u32, height: u32, fourcc: FourCC) -> io::Result<PixFormat> {
        let mut f = capture_format(width, height, fourcc);
        // SAFETY: f matches the ioctl's argument type.
        unsafe { xioctl(self.fd(), VIDIOC_S_FMT, &mut f)? };
        // SAFETY: for a capture type the driver fills `pix`.
        Ok(unsafe { f.fmt.pix })
    }

    pub fn start_stream(&self, buffer_count: u32) -> io::Result<Stream<'_>> {
        let mut req = request_buffers(buffer_count);
        // SAFETY: req matches the ioctl's argument type.
        unsafe { xioctl(self.fd(), VIDIOC_REQBUFS, &mut req)? };
        if req.count == 0 {
            return Err(io::Error::other("driver granted no buffers"));
        }

        let mut stream = Stream {
            dev: self,
            maps: Vec::new(),
            streaming: false,
        };
        for index in 0..req.count {
            let mut buf = new_buffer(index);
            // SAFETY: buf matches the ioctl's argument type.
            unsafe { xioctl(self.fd(), VIDIOC_QUERYBUF, &mut buf)? };
            let len = buf.length as usize;
            // SAFETY: the driver reports a valid mmap offset for this buffer.
            let p = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    self.fd(),
                    buf.m.offset as libc::off_t,
                )
            };
            if p == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            stream.maps.push((p as *mut u8, len));
            let mut buf = new_buffer(index);
            // SAFETY: buf matches the ioctl's argument type.
            unsafe { xioctl(self.fd(), VIDIOC_QBUF, &mut buf)? };
        }

        let mut typ = BUF_TYPE_VIDEO_CAPTURE as i32;
        // SAFETY: STREAMON takes a pointer to the buffer type.
        unsafe { xioctl(self.fd(), VIDIOC_STREAMON, &mut typ)? };
        stream.streaming = true;
        Ok(stream)
    }
}

fn new_buffer(index: u32) -> Buffer {
    // SAFETY: all-zero is a valid Buffer.
    let mut buf: Buffer = unsafe { zeroed() };
    buf.index = index;
    buf.typ = BUF_TYPE_VIDEO_CAPTURE;
    buf.memory = MEMORY_MMAP;
    buf
}

/// Maps a dequeued buffer back to its mapping: the driver's `index` must name
/// one of our buffers, and `bytesused` is clamped to that mapping's length so
/// the frame slice never reaches past it.
fn frame_span(
    maps: &[(*mut u8, usize)],
    index: u32,
    bytesused: u32,
) -> io::Result<(*mut u8, usize)> {
    let &(p, len) = usize::try_from(index)
        .ok()
        .and_then(|i| maps.get(i))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "driver dequeued buffer {index}, but only {} are mapped",
                    maps.len()
                ),
            )
        })?;
    let used = usize::try_from(bytesused).unwrap_or(usize::MAX).min(len);
    Ok((p, used))
}

pub struct Stream<'a> {
    dev: &'a Device,
    maps: Vec<(*mut u8, usize)>,
    streaming: bool,
}

impl Stream<'_> {
    /// Waits for the next frame and hands its bytes to `f`, then re-queues the buffer.
    pub fn next_frame<R>(
        &mut self,
        timeout: Duration,
        f: impl FnOnce(&[u8]) -> R,
    ) -> io::Result<R> {
        let fd = self.dev.fd();
        wait_readable(fd, timeout)?;

        let mut buf = new_buffer(0);
        // SAFETY: buf matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_DQBUF, &mut buf)? };
        let (index, bytesused) = (buf.index, buf.bytesused);
        // From here on the buffer is ours; the guard hands it back even if
        // `f` panics.
        let guard = RequeueGuard::new(move || {
            // SAFETY: buf still describes the buffer we just dequeued and
            // matches the ioctl's argument type.
            unsafe { xioctl(fd, VIDIOC_QBUF, &mut buf) }
        });
        let (p, used) = match frame_span(&self.maps, index, bytesused) {
            Ok(span) => span,
            Err(e) => {
                // Hand the buffer back so the queue does not shrink, then
                // report the frame_span error (the requeue result is not).
                let _ = guard.requeue();
                return Err(e);
            }
        };
        // SAFETY: frame_span checked that `used` lies within this buffer's mapping,
        // which stays valid until munmap in Drop.
        let data = unsafe { std::slice::from_raw_parts(p, used) };
        let result = f(data);
        guard.requeue()?;
        Ok(result)
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        if self.streaming {
            let mut typ = BUF_TYPE_VIDEO_CAPTURE as i32;
            // SAFETY: STREAMOFF takes a pointer to the buffer type.
            let _ = unsafe { xioctl(self.dev.fd(), VIDIOC_STREAMOFF, &mut typ) };
        }
        for &(p, len) in &self.maps {
            // SAFETY: each mapping came from mmap with exactly this length.
            unsafe { libc::munmap(p as *mut libc::c_void, len) };
        }
        // Release the driver's buffers so the next open can request its own.
        let mut req = request_buffers(0);
        // SAFETY: req matches the ioctl's argument type.
        let _ = unsafe { xioctl(self.dev.fd(), VIDIOC_REQBUFS, &mut req) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_the_kernel_headers() {
        // Values from <linux/videodev2.h> on x86_64 / 32-bit ARM.
        if size_of::<usize>() == 8 {
            assert_eq!(VIDIOC_S_FMT, 0xc0d0_5605);
            assert_eq!(VIDIOC_DQBUF, 0xc058_5611);
        } else {
            assert_eq!(VIDIOC_S_FMT, 0xc0cc_5605);
            assert_eq!(VIDIOC_DQBUF, 0xc044_5611);
        }
        assert_eq!(VIDIOC_ENUM_FMT, 0xc040_5602);
        assert_eq!(VIDIOC_REQBUFS, 0xc014_5608);
        assert_eq!(VIDIOC_STREAMON, 0x4004_5612);
        assert_eq!(VIDIOC_ENUM_FRAMESIZES, 0xc02c_564a);
    }

    #[test]
    fn fourcc_roundtrip() {
        let f = FourCC(*b"MJPG");
        assert_eq!(f.to_string(), "MJPG");
        assert_eq!(FourCC(f.code().to_le_bytes()), f);
    }

    #[test]
    fn fourcc_codes_and_display() {
        assert_eq!(FourCC(*b"MJPG").code(), 0x4750_4a4d);
        assert_eq!(FourCC(*b"YUYV").code(), 0x5659_5559);
        assert_eq!(FourCC(*b"NV12").code(), 0x3231_564e);
        assert_eq!(FourCC([b'A', 0, b' ', 0xff]).to_string(), "A???");
        assert_eq!(format!("{:?}", FourCC(*b"YUYV")), "FourCC(YUYV)");
    }

    #[test]
    fn struct_sizes_and_ioctl_numbers_follow_the_formula() {
        let ptr = size_of::<usize>();
        assert_eq!(size_of::<FmtDesc>(), 64);
        assert_eq!(size_of::<FrmSizeEnum>(), 44);
        assert_eq!(size_of::<PixFormat>(), 48);
        assert_eq!(size_of::<RequestBuffers>(), 20);
        assert_eq!(size_of::<Timecode>(), 16);
        assert_eq!(size_of::<Format>(), if ptr == 8 { 208 } else { 204 });
        // The kernel's v4l2_buffer is 88 bytes on 64-bit and 68 on 32-bit
        // (timeval is two longs), which the buffer ioctl numbers encode.
        assert_eq!(size_of::<Buffer>(), if ptr == 8 { 88 } else { 68 });
        assert_eq!(ioc(3, 15, 68), 0xc044_560f);
        assert_eq!(VIDIOC_QBUF, iowr(15, size_of::<Buffer>()));
        assert_eq!(VIDIOC_QUERYBUF, iowr(9, size_of::<Buffer>()));
        if ptr == 8 {
            assert_eq!(VIDIOC_QBUF, 0xc058_560f);
            assert_eq!(VIDIOC_QUERYBUF, 0xc058_5609);
        } else {
            assert_eq!(VIDIOC_QBUF, 0xc044_560f);
            assert_eq!(VIDIOC_QUERYBUF, 0xc044_5609);
        }
        assert_eq!(VIDIOC_STREAMOFF, 0x4004_5613);
    }

    // ---- fixtures -------------------------------------------------------

    /// A C ABI as far as these structs need it: the size (and alignment) of
    /// `long` and pointers. Everything else in them is u32/u8.
    #[derive(Clone, Copy)]
    struct Abi {
        long: usize,
    }
    /// 32-bit ARM EABI (Pi Zero).
    const ILP32: Abi = Abi { long: 4 };
    /// riscv64 (LicheeRV Nano) and x86_64 (the host).
    const LP64: Abi = Abi { long: 8 };
    const HOST: Abi = Abi {
        long: size_of::<usize>(),
    };

    /// Lays out a C struct from `(size, align)` fields the way the compiler
    /// does: returns each field's offset and the padded struct size.
    fn c_layout(fields: &[(usize, usize)]) -> (Vec<usize>, usize) {
        let mut off = 0usize;
        let mut align = 1usize;
        let mut offsets = Vec::new();
        for &(size, a) in fields {
            off = off.next_multiple_of(a);
            offsets.push(off);
            off += size;
            align = align.max(a);
        }
        (offsets, off.next_multiple_of(align))
    }

    /// `struct v4l2_buffer` field by field, as videodev2.h declares it.
    fn buffer_layout(abi: Abi) -> (Vec<usize>, usize) {
        c_layout(&[
            (4, 4),                   // index
            (4, 4),                   // type
            (4, 4),                   // bytesused
            (4, 4),                   // flags
            (4, 4),                   // field
            (2 * abi.long, abi.long), // timestamp (struct timeval)
            (16, 4),                  // timecode
            (4, 4),                   // sequence
            (4, 4),                   // memory
            (abi.long, abi.long),     // m (offset / userptr / planes / fd)
            (4, 4),                   // length
            (4, 4),                   // reserved2
            (4, 4),                   // request_fd
        ])
    }

    /// `struct v4l2_format`: type, then a 200-byte union that holds pointers.
    fn format_layout(abi: Abi) -> (Vec<usize>, usize) {
        c_layout(&[(4, 4), (200, abi.long)])
    }

    /// Every ioctl number this module issues, for one ABI.
    fn ioctl_table(abi: Abi) -> [u32; 9] {
        let buffer = buffer_layout(abi).1;
        let format = format_layout(abi).1;
        [
            iowr(2, 64),      // VIDIOC_ENUM_FMT
            iowr(5, format),  // VIDIOC_S_FMT
            iowr(8, 20),      // VIDIOC_REQBUFS
            iowr(9, buffer),  // VIDIOC_QUERYBUF
            iowr(15, buffer), // VIDIOC_QBUF
            iowr(17, buffer), // VIDIOC_DQBUF
            iow(18, 4),       // VIDIOC_STREAMON
            iow(19, 4),       // VIDIOC_STREAMOFF
            iowr(74, 44),     // VIDIOC_ENUM_FRAMESIZES
        ]
    }

    /// The bytes of a plain-old-data ioctl struct, padding included.
    fn bytes_of<T>(v: &T) -> &[u8] {
        // SAFETY: only used on values built with zeroed(), so padding bytes
        // are initialised too.
        unsafe { std::slice::from_raw_parts(ptr::from_ref(v).cast::<u8>(), size_of::<T>()) }
    }

    fn fmtdesc(pixelformat: u32, description: &[u8]) -> FmtDesc {
        // SAFETY: all-zero is a valid FmtDesc.
        let mut d: FmtDesc = unsafe { zeroed() };
        d.pixelformat = pixelformat;
        d.description[..description.len()].copy_from_slice(description);
        d
    }

    fn frmsize(typ: u32, words: [u32; 6]) -> FrmSizeEnum {
        // SAFETY: all-zero is a valid FrmSizeEnum.
        let mut fs: FrmSizeEnum = unsafe { zeroed() };
        fs.typ = typ;
        fs.size.stepwise = FrmSizeStepwise {
            min_width: words[0],
            max_width: words[1],
            step_width: words[2],
            min_height: words[3],
            max_height: words[4],
            step_height: words[5],
        };
        fs
    }

    fn null_device() -> Device {
        Device {
            file: OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/null")
                .unwrap(),
        }
    }

    // ---- layout and ioctl numbers ---------------------------------------

    #[test]
    fn c_layout_model_gives_the_kernel_sizes_on_both_abis() {
        // sizeof(struct v4l2_buffer) / sizeof(struct v4l2_format) per ABI.
        assert_eq!(buffer_layout(ILP32).1, 68);
        assert_eq!(buffer_layout(LP64).1, 88);
        assert_eq!(format_layout(ILP32).1, 204);
        assert_eq!(format_layout(LP64).1, 208);
        // LP64 pads after `field` (20 -> 24) and after request_fd (84 -> 88);
        // ILP32 has no padding at all.
        assert_eq!(buffer_layout(LP64).0[5], 24);
        assert_eq!(buffer_layout(ILP32).0[5], 20);
        assert_eq!(format_layout(LP64).0, [0, 8]);
        assert_eq!(format_layout(ILP32).0, [0, 4]);
        // The ABI-independent structs.
        assert_eq!(
            c_layout(&[(4, 4), (4, 4), (4, 4), (32, 1), (4, 4), (4, 4), (12, 4)]).1,
            64
        );
        assert_eq!(c_layout(&[(4, 4), (4, 4), (4, 4), (24, 4), (8, 4)]).1, 44);
        assert_eq!(
            c_layout(&[(4, 4), (4, 4), (4, 4), (4, 4), (1, 1), (3, 1)]).1,
            20
        );
    }

    #[test]
    fn rust_structs_follow_the_c_layout_of_the_host() {
        use std::mem::offset_of;
        let (off, size) = buffer_layout(HOST);
        assert_eq!(size_of::<Buffer>(), size);
        assert_eq!(
            [
                offset_of!(Buffer, index),
                offset_of!(Buffer, typ),
                offset_of!(Buffer, bytesused),
                offset_of!(Buffer, flags),
                offset_of!(Buffer, field),
                offset_of!(Buffer, timestamp),
                offset_of!(Buffer, timecode),
                offset_of!(Buffer, sequence),
                offset_of!(Buffer, memory),
                offset_of!(Buffer, m),
                offset_of!(Buffer, length),
                offset_of!(Buffer, reserved2),
                offset_of!(Buffer, request_fd),
            ],
            off[..]
        );
        let (off, size) = format_layout(HOST);
        assert_eq!(size_of::<Format>(), size);
        assert_eq!([offset_of!(Format, typ), offset_of!(Format, fmt)], off[..]);
        assert_eq!(size_of::<FormatUnion>(), 200);
        assert_eq!(size_of::<BufferM>(), HOST.long);
        assert_eq!(size_of::<FrmSizeUnion>(), 24);
        assert_eq!(size_of::<FrmSizeDiscrete>(), 8);
        // v4l2_pix_format is twelve u32s in this order.
        assert_eq!(offset_of!(PixFormat, pixelformat), 8);
        assert_eq!(offset_of!(PixFormat, bytesperline), 16);
        assert_eq!(offset_of!(PixFormat, sizeimage), 20);
        assert_eq!(offset_of!(PixFormat, xfer_func), 44);
        assert_eq!(offset_of!(FmtDesc, mbus_code), 48);
        assert_eq!(offset_of!(RequestBuffers, capabilities), 12);
        assert_eq!(offset_of!(Timecode, userbits), 12);
    }

    #[test]
    fn ioctl_tables_match_videodev2_h_for_arm32_and_for_riscv64_x86_64() {
        // As printed by a C program including <linux/videodev2.h> on each ABI.
        assert_eq!(
            ioctl_table(ILP32),
            [
                0xc040_5602,
                0xc0cc_5605,
                0xc014_5608,
                0xc044_5609,
                0xc044_560f,
                0xc044_5611,
                0x4004_5612,
                0x4004_5613,
                0xc02c_564a,
            ]
        );
        assert_eq!(
            ioctl_table(LP64),
            [
                0xc040_5602,
                0xc0d0_5605,
                0xc014_5608,
                0xc058_5609,
                0xc058_560f,
                0xc058_5611,
                0x4004_5612,
                0x4004_5613,
                0xc02c_564a,
            ]
        );
        // And the constants the code really passes are the host's row.
        assert_eq!(
            [
                VIDIOC_ENUM_FMT,
                VIDIOC_S_FMT,
                VIDIOC_REQBUFS,
                VIDIOC_QUERYBUF,
                VIDIOC_QBUF,
                VIDIOC_DQBUF,
                VIDIOC_STREAMON,
                VIDIOC_STREAMOFF,
                VIDIOC_ENUM_FRAMESIZES,
            ],
            ioctl_table(HOST)
        );
    }

    #[test]
    fn ioc_packs_direction_size_type_and_number_into_their_bit_fields() {
        // _IOC: nr in bits 0-7, type in 8-15, size in 16-29, direction in 30-31.
        let n = ioc(IOC_READ | IOC_WRITE, 0xab, 0x1234);
        assert_eq!(n & 0xff, 0xab);
        assert_eq!((n >> 8) & 0xff, u32::from(b'V'));
        assert_eq!((n >> 16) & 0x3fff, 0x1234);
        assert_eq!(n >> 30, 3);
        assert_eq!(iow(0, 0), 0x4000_5600);
        assert_eq!(iowr(0, 0), 0xc000_5600);
        assert_eq!(iow(7, 4) >> 30, IOC_WRITE);
        // The largest size the 14-bit field holds leaves the direction alone.
        assert_eq!(ioc(IOC_WRITE, 0xff, 0x3fff), 0x7fff_56ff);
        // Every struct we pass fits that field.
        for size in [
            size_of::<FmtDesc>(),
            size_of::<Format>(),
            size_of::<RequestBuffers>(),
            size_of::<Buffer>(),
            size_of::<FrmSizeEnum>(),
        ] {
            assert!(size < 1 << 14, "{size}");
        }
        // All nine requests are distinct numbers.
        let mut table = ioctl_table(HOST).to_vec();
        table.sort_unstable();
        table.dedup();
        assert_eq!(table.len(), 9);
    }

    // ---- FourCC ----------------------------------------------------------

    #[test]
    fn fourcc_edge_cases_never_panic_and_stay_four_characters() {
        // An all-zero code (a driver that filled nothing) and codes with
        // control, space, DEL and non-ASCII bytes.
        for bytes in [[0u8; 4], [0xff; 4], *b"\n\t\r ", [0x7f, b'a', 0x80, b'~']] {
            let f = FourCC(bytes);
            assert_eq!(f.to_string().chars().count(), 4, "{bytes:?}");
            assert_eq!(FourCC(f.code().to_le_bytes()), f);
        }
        assert_eq!(FourCC([0; 4]).code(), 0);
        assert_eq!(FourCC([0; 4]).to_string(), "????");
        assert_eq!(FourCC([0x7f, b'a', 0x80, b'~']).to_string(), "?a?~");
        // V4L2 marks big-endian variants by setting bit 31 (the last byte).
        let be = FourCC((FourCC(*b"RGBP").code() | 1 << 31).to_le_bytes());
        assert_eq!(be.to_string(), "RGB?");
        assert_ne!(be, FourCC(*b"RGBP"));
        // An unknown fourcc is carried as is, not rejected.
        assert_eq!(FourCC(*b"Zz9_").to_string(), "Zz9_");
        assert_eq!(format!("{:?}", FourCC([0, b'x', 0, 0])), "FourCC(?x??)");
    }

    #[test]
    fn fourcc_code_is_v4l2_fourcc_and_works_as_a_map_key() {
        // v4l2_fourcc(a, b, c, d) = a | b << 8 | c << 16 | d << 24.
        let v4l2_fourcc = |a: u8, b: u8, c: u8, d: u8| {
            u32::from(a) | u32::from(b) << 8 | u32::from(c) << 16 | u32::from(d) << 24
        };
        for s in [b"MJPG", b"YUYV", b"NV12", b"H264", b"RGB3", b"GREY"] {
            assert_eq!(FourCC(*s).code(), v4l2_fourcc(s[0], s[1], s[2], s[3]));
        }
        const JPEG: u32 = FourCC(*b"JPEG").code(); // usable in const context
        assert_eq!(JPEG, 0x4745_504a);
        let mut seen = std::collections::HashSet::new();
        assert!(seen.insert(FourCC(*b"MJPG")));
        assert!(!seen.insert(FourCC(0x4750_4a4du32.to_le_bytes())));
        assert!(seen.insert(FourCC(*b"GPJM"))); // byte order matters
    }

    #[test]
    fn ioc_reproduces_header_values_this_module_does_not_issue() {
        // Numbers printed from <linux/videodev2.h>; the formula must give them
        // too, so a wrong _IOC field layout cannot hide behind the nine used.
        const IOC_NONE: u32 = 0;
        // VIDIOC_QUERYCAP = _IOR('V', 0, struct v4l2_capability) (104 bytes).
        assert_eq!(ioc(IOC_READ, 0, 104), 0x8068_5600);
        // VIDIOC_G_FMT = _IOWR('V', 4, v4l2_format): ILP32 204, LP64 208 bytes.
        assert_eq!(iowr(4, format_layout(ILP32).1), 0xc0cc_5604);
        assert_eq!(iowr(4, format_layout(LP64).1), 0xc0d0_5604);
        // VIDIOC_STREAMON/_STREAMOFF carry an int in the kernel's direction.
        assert_eq!(iow(18, 4), 0x4004_5612);
        // _IO has no direction and no size.
        assert_eq!(ioc(IOC_NONE, 1, 0), 0x0000_5601);
        // v4l2_capability is 104 bytes on both ABIs (no long or pointer in it).
        assert_eq!(
            c_layout(&[(16, 1), (32, 1), (32, 1), (4, 4), (4, 4), (4, 4), (12, 4)]).1,
            104
        );
    }

    #[test]
    fn unknown_pixel_formats_survive_every_conversion_unchanged() {
        // A driver may report any 32-bit code, including ones this program has
        // never heard of, zero, or with the big-endian flag in bit 31.
        for code in [
            0u32,
            0xffff_ffff,
            0x8000_0000,
            0x0000_0001,
            0x4750_4a4d | 1 << 31,
        ] {
            let d = format_description(&fmtdesc(code, b"?\0"));
            assert_eq!(d.fourcc.code(), code);
            assert_eq!(d.fourcc.to_string().chars().count(), 4);
            // Requesting it puts the very same code on the wire.
            let f = capture_format(1, 1, d.fourcc);
            // SAFETY: capture_format wrote `pix`.
            assert_eq!(unsafe { f.fmt.pix }.pixelformat, code);
        }
        // Printable but unknown names are shown, not mapped to a known one.
        let d = format_description(&fmtdesc(FourCC(*b"Q420").code(), b"made up\0"));
        assert_eq!(d.fourcc.to_string(), "Q420");
        assert_eq!(d.description, "made up");
        assert_ne!(d.fourcc, FourCC(*b"YUYV"));
        // Case matters: a lower-case code is another format.
        assert_ne!(FourCC(*b"mjpg"), FourCC(*b"MJPG"));
        assert_ne!(FourCC(*b"mjpg").code(), FourCC(*b"MJPG").code());
    }

    // ---- decoding what the driver returns --------------------------------

    #[test]
    fn format_description_decodes_the_fixed_c_string_field() {
        let d = format_description(&fmtdesc(0x4750_4a4d, b"Motion-JPEG\0"));
        assert_eq!(d.fourcc, FourCC(*b"MJPG"));
        assert_eq!(d.description, "Motion-JPEG");
        // Stale bytes after the terminator are not part of the string.
        let d = format_description(&fmtdesc(0, b"YUYV 4:2:2\0garbage"));
        assert_eq!(d.description, "YUYV 4:2:2");
        assert_eq!(d.fourcc, FourCC([0; 4]));
        // An empty description and one that is not UTF-8.
        assert_eq!(format_description(&fmtdesc(1, b"")).description, "");
        assert_eq!(
            format_description(&fmtdesc(1, b"caf\xe9\0")).description,
            "caf\u{fffd}"
        );
    }

    #[test]
    fn format_description_keeps_a_field_filled_without_a_terminator() {
        // 32 bytes and no NUL: the text used to be dropped (empty string).
        let full = [b'x'; 32];
        let d = format_description(&fmtdesc(FourCC(*b"NV12").code(), &full));
        assert_eq!(d.description, "x".repeat(32));
        assert_eq!(d.fourcc, FourCC(*b"NV12"));
        // 31 characters plus the terminator is the longest proper string.
        let mut longest = [b'y'; 32];
        longest[31] = 0;
        assert_eq!(
            format_description(&fmtdesc(0, &longest)).description,
            "y".repeat(31)
        );
    }

    #[test]
    fn frame_size_reads_the_union_member_the_type_names() {
        // Discrete: width, height are the first two words; enumeration goes on.
        let fs = frmsize(FRMSIZE_TYPE_DISCRETE, [1920, 1080, 7, 7, 7, 7]);
        assert_eq!(frame_size(&fs), ((1920, 1080), true));
        // Continuous (2) and stepwise (3): the maximum, and it is the last entry.
        for typ in [2, 3] {
            let fs = frmsize(typ, [32, 3280, 2, 32, 2464, 2]);
            assert_eq!(frame_size(&fs), ((3280, 2464), false));
        }
        // A type the driver left at zero or invented ends the enumeration too.
        for typ in [0, 4, u32::MAX] {
            assert!(!frame_size(&frmsize(typ, [1, 2, 3, 4, 5, 6])).1);
        }
        // Zero and extreme sizes pass through unchanged for the caller to judge.
        let fs = frmsize(FRMSIZE_TYPE_DISCRETE, [0; 6]);
        assert_eq!(frame_size(&fs), ((0, 0), true));
        let fs = frmsize(FRMSIZE_TYPE_DISCRETE, [u32::MAX, 1, 0, 0, 0, 0]);
        assert_eq!(frame_size(&fs), ((u32::MAX, 1), true));
        // The union sits at byte 12, right after index, pixel_format and type.
        let fs = frmsize(
            FRMSIZE_TYPE_DISCRETE,
            [0x0102_0304, 0x0506_0708, 0, 0, 0, 0],
        );
        assert_eq!(bytes_of(&fs)[12..20], [4, 3, 2, 1, 8, 7, 6, 5]);
    }

    // ---- encoding what we send -------------------------------------------

    #[test]
    fn capture_format_sets_only_type_size_and_pixel_format() {
        let f = capture_format(640, 480, FourCC(*b"MJPG"));
        assert_eq!(f.typ, BUF_TYPE_VIDEO_CAPTURE);
        // SAFETY: capture_format wrote `pix`.
        let pix = unsafe { f.fmt.pix };
        assert_eq!((pix.width, pix.height), (640, 480));
        assert_eq!(pix.pixelformat, 0x4750_4a4d);
        assert_eq!(
            (pix.field, pix.bytesperline, pix.sizeimage, pix.colorspace),
            (0, 0, 0, 0)
        );
        // On the wire: type, padding up to the union, three words, all else zero.
        let bytes = bytes_of(&f);
        let at = std::mem::offset_of!(Format, fmt);
        assert_eq!(bytes[..4], 1u32.to_le_bytes());
        assert!(bytes[4..at].iter().all(|&b| b == 0));
        assert_eq!(bytes[at..at + 4], 640u32.to_le_bytes());
        assert_eq!(bytes[at + 4..at + 8], 480u32.to_le_bytes());
        assert_eq!(&bytes[at + 8..at + 12], b"MJPG");
        assert!(bytes[at + 12..].iter().all(|&b| b == 0));
        assert_eq!(bytes.len() - at, 200);
    }

    #[test]
    fn capture_format_passes_zero_odd_and_huge_sizes_to_the_driver() {
        // Negotiation is the driver's job: nothing is rounded or rejected here.
        for (w, h) in [(0, 0), (1, 1), (641, 479), (u32::MAX, u32::MAX)] {
            let f = capture_format(w, h, FourCC([0; 4]));
            // SAFETY: capture_format wrote `pix`.
            let pix = unsafe { f.fmt.pix };
            assert_eq!((pix.width, pix.height, pix.pixelformat), (w, h, 0));
        }
        // What the driver answers is read back through the same union member,
        // odd strides and all.
        let mut f = capture_format(641, 479, FourCC(*b"YUYV"));
        f.fmt.pix = PixFormat {
            width: 640,
            height: 480,
            pixelformat: FourCC(*b"YUYV").code(),
            bytesperline: 1283,
            sizeimage: 1283 * 480,
            ..Default::default()
        };
        // SAFETY: `pix` was just written.
        let pix = unsafe { f.fmt.pix };
        assert_eq!((pix.bytesperline, pix.sizeimage), (1283, 615_840));
        let at = std::mem::offset_of!(Format, fmt);
        assert_eq!(bytes_of(&f)[at + 16..at + 20], 1283u32.to_le_bytes());
        // PixFormat::default() is the all-zero struct.
        assert!(bytes_of(&PixFormat::default()).iter().all(|&b| b == 0));
    }

    #[test]
    fn request_buffers_asks_for_mmap_capture_buffers() {
        for count in [0, 1, 4, u32::MAX] {
            let r = request_buffers(count);
            assert_eq!((r.count, r.typ, r.memory), (count, 1, 1));
            assert_eq!((r.capabilities, r.flags, r.reserved), (0, 0, [0; 3]));
        }
        // count, type, memory, capabilities, flags + reserved.
        let r = request_buffers(0x0403_0201);
        let mut wire = [0u8; 20];
        wire[..4].copy_from_slice(&[1, 2, 3, 4]);
        wire[4] = 1;
        wire[8] = 1;
        assert_eq!(bytes_of(&r), wire);
    }

    #[test]
    fn new_buffer_sets_three_fields_and_leaves_every_other_byte_zero() {
        for index in [0, 1, 31, u32::MAX] {
            let b = new_buffer(index);
            let mut bytes = bytes_of(&b).to_vec();
            assert_eq!(bytes.len(), buffer_layout(HOST).1);
            let memory = std::mem::offset_of!(Buffer, memory);
            assert_eq!(bytes[..4], index.to_le_bytes());
            assert_eq!(bytes[4..8], BUF_TYPE_VIDEO_CAPTURE.to_le_bytes());
            assert_eq!(bytes[memory..memory + 4], MEMORY_MMAP.to_le_bytes());
            bytes[..8].fill(0);
            bytes[memory..memory + 4].fill(0);
            assert!(bytes.iter().all(|&x| x == 0), "index {index}");
            // SAFETY: every member of the zeroed union is a plain integer.
            assert_eq!(unsafe { b.m.offset }, 0);
            assert_eq!(b.timestamp, [0, 0]);
            assert_eq!((b.sequence, b.reserved2, b.field, b.flags), (0, 0, 0, 0));
        }
    }

    #[test]
    fn buffer_union_offset_shares_its_low_bytes_with_userptr() {
        // m.offset is what mmap gets; on little-endian it is the low half of
        // the pointer-sized union, and writing it leaves the rest alone.
        let mut b = new_buffer(0);
        b.m.offset = 0x8000_1000;
        let at = std::mem::offset_of!(Buffer, m);
        let bytes = bytes_of(&b);
        assert_eq!(bytes[at..at + 4], 0x8000_1000u32.to_le_bytes());
        assert!(
            bytes[at + 4..at + size_of::<BufferM>()]
                .iter()
                .all(|&x| x == 0)
        );
        // SAFETY: plain integers; the whole union was zero before the write.
        assert_eq!(unsafe { b.m.userptr }, 0x8000_1000);
        // An offset with the top bit set must not go negative on its way to
        // mmap where off_t is 64 bits wide.
        if size_of::<libc::off_t>() == 8 {
            // SAFETY: as above.
            assert_eq!(unsafe { b.m.offset } as libc::off_t, 0x8000_1000);
        }
    }

    // ---- timeouts and errors ---------------------------------------------

    #[test]
    fn poll_timeout_is_whole_milliseconds_and_saturates() {
        assert_eq!(poll_timeout_ms(Duration::ZERO), 0);
        assert_eq!(poll_timeout_ms(Duration::from_millis(1)), 1);
        assert_eq!(poll_timeout_ms(Duration::from_millis(2500)), 2500);
        assert_eq!(poll_timeout_ms(Duration::from_micros(1999)), 1);
        assert_eq!(poll_timeout_ms(Duration::from_secs(3)), 3000);
        let max = i32::MAX as u64;
        assert_eq!(poll_timeout_ms(Duration::from_millis(max)), i32::MAX);
        assert_eq!(poll_timeout_ms(Duration::from_millis(max + 1)), i32::MAX);
        // Never negative: a negative timeout would make poll wait forever.
        assert_eq!(poll_timeout_ms(Duration::MAX), i32::MAX);
    }

    #[test]
    fn xioctl_reports_the_os_error_of_a_closed_descriptor() {
        // -1 is never an open descriptor, so nothing is reached: EBADF.
        let mut req = request_buffers(1);
        // SAFETY: req matches the ioctl's argument type; the fd is invalid.
        let err = unsafe { xioctl(-1, VIDIOC_REQBUFS, &mut req) }.unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EBADF));
        assert_eq!(req.count, 1); // the argument is untouched
        let mut typ = BUF_TYPE_VIDEO_CAPTURE as i32;
        // SAFETY: as above.
        let err = unsafe { xioctl(-1, VIDIOC_STREAMOFF, &mut typ) }.unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EBADF));
    }

    #[test]
    fn a_node_that_is_not_v4l2_gives_enotty_not_an_empty_list() {
        // Only EINVAL ends an enumeration; any other error must surface, or a
        // wrong device node would look like a camera with no formats.
        let dev = null_device();
        let err = dev.enum_formats().err().unwrap();
        assert_eq!(err.raw_os_error(), Some(libc::ENOTTY));
        let err = dev.enum_framesizes(FourCC([0; 4])).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ENOTTY));
        let err = dev.set_format(0, 0, FourCC([0; 4])).err().unwrap();
        assert_eq!(err.raw_os_error(), Some(libc::ENOTTY));
        for count in [0, 1, u32::MAX] {
            let err = dev.start_stream(count).err().unwrap();
            assert_eq!(err.raw_os_error(), Some(libc::ENOTTY), "count {count}");
        }
    }

    #[test]
    fn next_frame_fails_before_calling_the_closure_and_drop_unmaps() {
        // A fake stream over /dev/null with one mapping standing in for a
        // driver buffer: /dev/null polls readable, DQBUF fails.
        //
        // The mapping is a MAP_SHARED view of a memfd holding a sentinel. After
        // Drop, probing the address with msync is racy: any other thread may
        // map something at the freed address at once and msync then succeeds.
        // Instead read the address through /proc/self/mem: while our mapping
        // is alive it yields the sentinel; once unmapped it fails (EIO) or
        // yields someone else's bytes, never our sentinel, since nobody else
        // maps our private memfd.
        use std::os::unix::fs::FileExt;
        use std::os::unix::io::FromRawFd;
        const SENTINEL: &[u8; 16] = b"tv-msync-sentin\n";
        let dev = null_device();
        let len = 4096;
        // SAFETY: memfd_create with a NUL-terminated name.
        let fd = unsafe { libc::memfd_create(c"tv-v4l2-test".as_ptr(), 0) };
        assert!(fd >= 0, "memfd_create: {}", io::Error::last_os_error());
        // SAFETY: fd is a fresh descriptor we own.
        let memfd = unsafe { std::fs::File::from_raw_fd(fd) };
        memfd.set_len(len as u64).unwrap();
        memfd.write_all_at(SENTINEL, 0).unwrap();
        // SAFETY: a shared mapping of the memfd, `len` bytes.
        let p = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                memfd.as_raw_fd(),
                0,
            )
        };
        assert_ne!(p, libc::MAP_FAILED);
        let mem = std::fs::File::open("/proc/self/mem").unwrap();
        let sees_sentinel = || {
            let mut buf = [0u8; 16];
            matches!(mem.read_at(&mut buf, p as u64), Ok(16)) && &buf == SENTINEL
        };
        assert!(sees_sentinel(), "probe must see the live mapping");
        let mut stream = Stream {
            dev: &dev,
            maps: vec![(p.cast::<u8>(), len)],
            streaming: true,
        };
        let mut called = false;
        let err = stream
            .next_frame(Duration::from_secs(5), |_| called = true)
            .unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ENOTTY));
        assert!(!called);
        assert!(sees_sentinel(), "next_frame must not unmap");
        // Drop: STREAMOFF and REQBUFS(0) fail quietly, the mapping goes away.
        drop(stream);
        assert!(!sees_sentinel(), "Drop must unmap the buffer");
    }

    #[test]
    fn open_missing_device_is_a_clear_error() {
        let err = Device::open("/dev/video-does-not-exist-999").err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn ioctl_on_a_non_v4l2_fd_fails_without_panicking() {
        let dev = Device {
            file: File::open("/dev/null").unwrap(),
        };
        assert!(dev.enum_formats().is_err());
        assert!(dev.enum_framesizes(FourCC(*b"MJPG")).is_err());
        assert!(dev.set_format(640, 480, FourCC(*b"MJPG")).is_err());
        assert!(dev.start_stream(2).is_err());
    }

    #[test]
    fn frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused() {
        let mut a = [0u8; 16];
        let mut b = [0u8; 8];
        let maps = [(a.as_mut_ptr(), a.len()), (b.as_mut_ptr(), b.len())];
        // An index the driver never gave us must be an error, not a panic.
        for bad in [2, 3, u32::MAX] {
            let err = frame_span(&maps, bad, 4).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert!(err.to_string().contains("only 2 are mapped"), "{err}");
        }
        assert!(frame_span(&[], 0, 0).is_err());
        // bytesused past the mapping is clamped to the mapping's length.
        assert_eq!(frame_span(&maps, 1, 1000).unwrap(), (b.as_mut_ptr(), 8));
        assert_eq!(
            frame_span(&maps, 0, u32::MAX).unwrap(),
            (a.as_mut_ptr(), 16)
        );
        assert_eq!(frame_span(&maps, 0, 5).unwrap(), (a.as_mut_ptr(), 5));
        assert_eq!(frame_span(&maps, 1, 0).unwrap(), (b.as_mut_ptr(), 0));
    }

    #[test]
    fn new_buffer_is_zeroed_capture_mmap() {
        let b = new_buffer(3);
        assert_eq!((b.index, b.typ, b.memory), (3, 1, 1));
        assert_eq!((b.bytesused, b.length, b.request_fd), (0, 0, 0));
    }

    // ---- audit faults F1-F3, F5-F7 (docs/unsafe-abi-audit.md 3.3) --------

    /// A pipe as (read end, write end), both close-on-exec.
    fn pipe() -> (File, File) {
        use std::os::unix::io::FromRawFd;
        let mut fds = [0i32; 2];
        // SAFETY: fds has room for the two descriptors pipe2 writes.
        assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
        // SAFETY: both descriptors are fresh and owned by nobody else.
        unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
    }

    #[test]
    #[cfg_attr(miri, ignore)] // real syscalls
    fn wait_readable_reports_hangup() {
        // F2: write end closed -> POLLHUP (and no POLLIN) on the read end.
        let (r, w) = pipe();
        drop(w);
        let t = Instant::now();
        let err = wait_readable(r.as_raw_fd(), Duration::from_secs(5)).unwrap_err();
        assert_ne!(err.kind(), io::ErrorKind::TimedOut);
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
        assert!(err.to_string().contains("POLLHUP"), "{err}");
        assert!(t.elapsed() < Duration::from_secs(4));
    }

    #[test]
    #[cfg_attr(miri, ignore)] // real syscalls
    fn wait_readable_returns_for_data_and_times_out_on_an_empty_pipe() {
        let (r, mut w) = pipe();
        let err = wait_readable(r.as_raw_fd(), Duration::from_millis(20)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        io::Write::write_all(&mut w, b"x").unwrap();
        wait_readable(r.as_raw_fd(), Duration::from_secs(5)).unwrap();
        // Data left in a pipe whose writer is gone: POLLIN | POLLHUP, and
        // POLLIN wins (a frame that is ready is still handed out).
        drop(w);
        wait_readable(r.as_raw_fd(), Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn revents_error_bits_fail_only_without_pollin() {
        use libc::{POLLERR, POLLHUP, POLLIN, POLLNVAL, POLLPRI};
        assert!(readable_from_revents(POLLIN).unwrap());
        assert!(readable_from_revents(POLLIN | POLLERR).unwrap());
        assert!(readable_from_revents(POLLIN | POLLHUP).unwrap());
        assert!(!readable_from_revents(0).unwrap());
        assert!(!readable_from_revents(POLLPRI).unwrap());
        for (bits, name) in [
            (POLLHUP, "POLLHUP"),
            (POLLERR, "POLLERR"),
            (POLLERR | POLLHUP, "POLLHUP"),
            (POLLNVAL, "POLLNVAL"),
            (POLLNVAL | POLLIN, "POLLNVAL"),
        ] {
            let err = readable_from_revents(bits).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::BrokenPipe, "{bits:#x}");
            assert!(err.to_string().contains(name), "{bits:#x}: {err}");
        }
    }

    #[test]
    #[cfg_attr(miri, ignore)] // real syscalls
    fn next_frame_reports_a_hangup_before_dequeuing() {
        // A "device" whose fd hangs up: the old loop took POLLHUP as readable
        // and went on to DQBUF (ENOTTY on a pipe).
        let (r, w) = pipe();
        drop(w);
        let dev = Device { file: r };
        let mut stream = Stream {
            dev: &dev,
            maps: Vec::new(),
            streaming: false,
        };
        let mut called = false;
        let err = stream
            .next_frame(Duration::from_secs(5), |_| called = true)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe, "{err}");
        assert!(!called);
    }

    #[test]
    fn remaining_poll_ms_counts_down_to_the_deadline_and_never_negative() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        assert_eq!(remaining_poll_ms(at(200), now), Some(200));
        assert_eq!(remaining_poll_ms(at(200), at(150)), Some(50));
        assert_eq!(remaining_poll_ms(at(200), at(200)), None);
        assert_eq!(remaining_poll_ms(at(200), at(900)), None);
        // Under a millisecond left: 0, so poll checks once and the wait ends.
        let d = now + Duration::from_micros(999);
        assert_eq!(remaining_poll_ms(d, now), Some(0));
        let d = now + Duration::from_micros(1999);
        assert_eq!(remaining_poll_ms(d, now), Some(1));
    }

    static SIGUSR1_HITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    extern "C" fn count_sigusr1(_: libc::c_int) {
        SIGUSR1_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    #[cfg_attr(miri, ignore)] // signals and real syscalls
    fn eintr_does_not_extend_the_timeout() {
        use std::os::unix::thread::JoinHandleExt;
        use std::sync::atomic::Ordering;
        use std::sync::mpsc;
        // F5. A no-op SIGUSR1 handler without SA_RESTART, so every signal makes
        // the blocked poll return EINTR. (poll is never restarted anyway, but
        // say so.) A process-wide timer is not enough under the test harness:
        // the signal would land on another thread. So it is sent with
        // pthread_kill to the thread that waits, every 20 ms.
        // SAFETY: a zeroed sigaction with a valid handler and an empty mask.
        unsafe {
            let mut sa: libc::sigaction = zeroed();
            sa.sa_sigaction = count_sigusr1 as extern "C" fn(libc::c_int) as libc::sighandler_t;
            sa.sa_flags = 0;
            libc::sigemptyset(&mut sa.sa_mask);
            assert_eq!(libc::sigaction(libc::SIGUSR1, &sa, ptr::null_mut()), 0);
        }
        let (r, w) = pipe(); // no data, writer kept open: poll blocks
        let fd = r.as_raw_fd();
        let hits_before = SIGUSR1_HITS.load(Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let t = Instant::now();
            let res = wait_readable(fd, Duration::from_millis(200));
            let _ = tx.send((res, t.elapsed()));
        });
        let start = Instant::now();
        let outcome = loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(outcome) => break Some(outcome),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            }
            if start.elapsed() > Duration::from_secs(5) {
                break None;
            }
            // SAFETY: `waiter` is not joined yet, so its pthread_t is valid
            // (a thread that just finished only gets ESRCH or nothing).
            unsafe { libc::pthread_kill(waiter.as_pthread_t() as _, libc::SIGUSR1) };
        };
        let Some((res, elapsed)) = outcome else {
            // The waiter gets no more signals, so an old-style loop ends its
            // last 200 ms and exits; leave it detached and keep the fds alive.
            std::mem::forget((r, w));
            panic!("wait_readable still waiting after 5 s: EINTR restarts the timeout");
        };
        waiter.join().unwrap();
        assert!(
            SIGUSR1_HITS.load(Ordering::Relaxed) > hits_before,
            "no signal reached the waiting thread"
        );
        assert_eq!(res.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(elapsed >= Duration::from_millis(190), "{elapsed:?}");
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        drop((r, w));
    }

    #[test]
    fn requeue_guard_requeues_on_panic() {
        // F3, the sketch as written.
        let requeued = std::cell::Cell::new(0);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = RequeueGuard::new(|| requeued.set(requeued.get() + 1));
            panic!("consumer failed");
        }));
        assert!(r.is_err());
        assert_eq!(requeued.get(), 1);
    }

    #[test]
    fn requeue_guard_reports_an_explicit_requeue_and_runs_once() {
        let calls = std::cell::Cell::new(0);
        let g = RequeueGuard::new(|| {
            calls.set(calls.get() + 1);
            Err::<(), _>(io::Error::from_raw_os_error(libc::ENODEV))
        });
        let err = g.requeue().unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ENODEV));
        assert_eq!(calls.get(), 1); // Drop did not requeue a second time
        // Dropped without an explicit requeue (an early return): once.
        drop(RequeueGuard::new(|| calls.set(calls.get() + 1)));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn enumeration_stops_for_a_driver_that_never_says_einval() {
        // F6, the sketch as written.
        let n = enumerate(|i| Ok(Some(i))); // never ends
        assert!(n.unwrap().len() <= 256);
        // The cap returns what was found, in order.
        assert_eq!(
            enumerate(|i| Ok(Some(i))).unwrap(),
            (0..ENUM_LIMIT).collect::<Vec<_>>()
        );
    }

    #[test]
    fn enumeration_ends_at_none_and_passes_errors_through() {
        let mut asked = Vec::new();
        let v = enumerate(|i| {
            asked.push(i);
            Ok((i < 3).then_some(i * 10))
        })
        .unwrap();
        assert_eq!(v, [0, 10, 20]);
        assert_eq!(asked, [0, 1, 2, 3]); // nothing asked after the end
        assert!(enumerate(|_| Ok(None::<u32>)).unwrap().is_empty());
        let err = enumerate(|i| {
            if i == 2 {
                Err(io::Error::from_raw_os_error(libc::EIO))
            } else {
                Ok(Some(i))
            }
        })
        .unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EIO));
    }

    #[test]
    fn buffer_is_the_time32_layout_on_32_bit_and_lp64_elsewhere() {
        // F1: the layout is a choice (the kernel's time32 v4l2_buffer on
        // arm32, not musl 1.2's 80-byte time64 one); pin it so a change to it
        // fails here, not on the board.
        use std::mem::offset_of;
        let timestamp = size_of::<[libc::c_long; 2]>();
        #[cfg(target_pointer_width = "32")]
        {
            assert_eq!(size_of::<Buffer>(), 68);
            assert_eq!(offset_of!(Buffer, timestamp), 20);
            assert_eq!(timestamp, 8);
            assert_eq!(VIDIOC_QUERYBUF, 0xc044_5609);
            assert_eq!(VIDIOC_QBUF, 0xc044_560f);
            assert_eq!(VIDIOC_DQBUF, 0xc044_5611);
        }
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(size_of::<Buffer>(), 88);
            assert_eq!(offset_of!(Buffer, timestamp), 24);
            assert_eq!(timestamp, 16);
            assert_eq!(VIDIOC_QUERYBUF, 0xc058_5609);
            assert_eq!(VIDIOC_QBUF, 0xc058_560f);
            assert_eq!(VIDIOC_DQBUF, 0xc058_5611);
        }
        assert_eq!(
            offset_of!(Buffer, timecode),
            offset_of!(Buffer, timestamp) + timestamp
        );
    }

    #[test]
    fn every_request_encodes_the_size_of_the_struct_it_is_used_with() {
        // F7: what xioctl now checks in debug builds, for every capture request.
        for (req, size, name) in [
            (VIDIOC_ENUM_FMT, size_of::<FmtDesc>(), "ENUM_FMT"),
            (VIDIOC_S_FMT, size_of::<Format>(), "S_FMT"),
            (VIDIOC_REQBUFS, size_of::<RequestBuffers>(), "REQBUFS"),
            (VIDIOC_QUERYBUF, size_of::<Buffer>(), "QUERYBUF"),
            (VIDIOC_QBUF, size_of::<Buffer>(), "QBUF"),
            (VIDIOC_DQBUF, size_of::<Buffer>(), "DQBUF"),
            (VIDIOC_STREAMON, size_of::<i32>(), "STREAMON"),
            (VIDIOC_STREAMOFF, size_of::<i32>(), "STREAMOFF"),
            (
                VIDIOC_ENUM_FRAMESIZES,
                size_of::<FrmSizeEnum>(),
                "ENUM_FRAMESIZES",
            ),
        ] {
            assert_eq!(ioc_size(req), size, "VIDIOC_{name}");
        }
        assert_eq!(ioc_size(ioc(3, 0xff, 0x3fff)), 0x3fff);
        assert_eq!(ioc_size(iow(18, 4)), 4);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "encodes a 20-byte argument, but a 4-byte i32 was passed")]
    fn xioctl_rejects_a_struct_that_does_not_match_the_request() {
        // F7: REQBUFS wants a 20-byte v4l2_requestbuffers. Before the check
        // this reached the kernel (EBADF here, a wrong read on a real fd).
        let mut wrong = 0i32;
        // SAFETY: the fd is invalid, so the kernel touches nothing; the
        // mismatch is what is under test.
        let _ = unsafe { xioctl(-1, VIDIOC_REQBUFS, &mut wrong) };
    }
}

/// Memory-to-memory (M2M) encoding: the multi-planar formats and buffers, the
/// OUTPUT queue, controls, stream parameters and encoder commands a stateful
/// V4L2 encoder needs, and a safe [`m2m::Encoder`] on top of them. Written for
/// the Raspberry Pi's hardware H.264 encoder (bcm2835-codec, `/dev/video11`).
///
/// Layouts and numbers follow `linux/videodev2.h` / `linux/v4l2-controls.h`;
/// the compile-time assertions hold for both 32-bit ARM and 64-bit targets.
///
/// `v4l2_buffer` keeps the layout of the capture path above: its `timeval`
/// is two `long`s (68 bytes on 32-bit ARM), not musl's 64-bit `time_t`
/// timeval (80 bytes). The kernel serves the 68-byte layout through its
/// `VIDIOC_*_TIME32` compat ioctls (CONFIG_COMPAT_32BIT_TIME, on by default);
/// timestamps here are monotonic stream times, so 32-bit seconds are plenty.
#[allow(dead_code)] // wired into recording by pi-record; until then only tests use it
pub mod m2m {
    use super::*;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::{BorrowedFd, RawFd};

    // --- capability flags (v4l2_capability.capabilities / device_caps) ---
    pub const CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
    pub const CAP_VIDEO_OUTPUT: u32 = 0x0000_0002;
    pub const CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x0000_1000;
    pub const CAP_VIDEO_OUTPUT_MPLANE: u32 = 0x0000_2000;
    pub const CAP_VIDEO_M2M_MPLANE: u32 = 0x0000_4000;
    pub const CAP_VIDEO_M2M: u32 = 0x0000_8000;
    pub const CAP_STREAMING: u32 = 0x0400_0000;
    pub const CAP_DEVICE_CAPS: u32 = 0x8000_0000;

    // --- buffer types and memory ---
    pub const BUF_TYPE_VIDEO_CAPTURE: u32 = super::BUF_TYPE_VIDEO_CAPTURE;
    pub const BUF_TYPE_VIDEO_OUTPUT: u32 = 2;
    pub const BUF_TYPE_VIDEO_CAPTURE_MPLANE: u32 = 9;
    pub const BUF_TYPE_VIDEO_OUTPUT_MPLANE: u32 = 10;
    pub const MEMORY_MMAP: u32 = super::MEMORY_MMAP;
    pub const MEMORY_DMABUF: u32 = 4;
    pub const FIELD_NONE: u32 = 1;
    pub const VIDEO_MAX_PLANES: usize = 8;

    // --- buffer flags ---
    pub const BUF_FLAG_KEYFRAME: u32 = 0x0000_0008;
    pub const BUF_FLAG_PFRAME: u32 = 0x0000_0010;
    pub const BUF_FLAG_BFRAME: u32 = 0x0000_0020;
    pub const BUF_FLAG_ERROR: u32 = 0x0000_0040;
    pub const BUF_FLAG_TIMESTAMP_COPY: u32 = 0x0000_4000;
    pub const BUF_FLAG_LAST: u32 = 0x0010_0000;

    // --- pixel formats ---
    pub const PIX_FMT_YUV420: FourCC = FourCC(*b"YU12");
    pub const PIX_FMT_NV12: FourCC = FourCC(*b"NV12");
    pub const PIX_FMT_H264: FourCC = FourCC(*b"H264");

    // --- codec controls (V4L2_CID_CODEC_BASE = V4L2_CTRL_CLASS_CODEC | 0x900) ---
    pub const CID_CODEC_BASE: u32 = 0x0099_0900;
    pub const CID_MPEG_VIDEO_GOP_SIZE: u32 = CID_CODEC_BASE + 203;
    pub const CID_MPEG_VIDEO_BITRATE_MODE: u32 = CID_CODEC_BASE + 206;
    pub const CID_MPEG_VIDEO_BITRATE: u32 = CID_CODEC_BASE + 207;
    pub const CID_MPEG_VIDEO_BITRATE_PEAK: u32 = CID_CODEC_BASE + 208;
    pub const CID_MPEG_VIDEO_REPEAT_SEQ_HEADER: u32 = CID_CODEC_BASE + 226;
    pub const CID_MPEG_VIDEO_FORCE_KEY_FRAME: u32 = CID_CODEC_BASE + 229;
    pub const CID_MPEG_VIDEO_H264_MIN_QP: u32 = CID_CODEC_BASE + 353;
    pub const CID_MPEG_VIDEO_H264_MAX_QP: u32 = CID_CODEC_BASE + 354;
    pub const CID_MPEG_VIDEO_H264_I_PERIOD: u32 = CID_CODEC_BASE + 358;
    pub const CID_MPEG_VIDEO_H264_LEVEL: u32 = CID_CODEC_BASE + 359;
    pub const CID_MPEG_VIDEO_H264_PROFILE: u32 = CID_CODEC_BASE + 363;

    pub const BITRATE_MODE_VBR: i32 = 0;
    pub const BITRATE_MODE_CBR: i32 = 1;

    pub const H264_PROFILE_BASELINE: i32 = 0;
    pub const H264_PROFILE_CONSTRAINED_BASELINE: i32 = 1;
    pub const H264_PROFILE_MAIN: i32 = 2;
    pub const H264_PROFILE_HIGH: i32 = 4;

    pub const H264_LEVEL_3_1: i32 = 9;
    pub const H264_LEVEL_3_2: i32 = 10;
    pub const H264_LEVEL_4_0: i32 = 11;
    pub const H264_LEVEL_4_1: i32 = 12;
    pub const H264_LEVEL_4_2: i32 = 13;

    // --- encoder commands ---
    pub const ENC_CMD_START: u32 = 0;
    pub const ENC_CMD_STOP: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct Capability {
        pub driver: [u8; 16],
        pub card: [u8; 32],
        pub bus_info: [u8; 32],
        pub version: u32,
        pub capabilities: u32,
        pub device_caps: u32,
        reserved: [u32; 3],
    }

    fn c_string(bytes: &[u8]) -> String {
        CStr::from_bytes_until_nul(bytes)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
    }

    impl Capability {
        pub fn driver(&self) -> String {
            c_string(&self.driver)
        }

        pub fn card(&self) -> String {
            c_string(&self.card)
        }

        /// The capabilities of this device node: `device_caps` when the driver
        /// fills it (V4L2_CAP_DEVICE_CAPS), else the whole-device set.
        pub fn caps(&self) -> u32 {
            if self.capabilities & CAP_DEVICE_CAPS != 0 {
                self.device_caps
            } else {
                self.capabilities
            }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default, Debug)]
    pub struct PlanePixFormat {
        pub sizeimage: u32,
        pub bytesperline: u32,
        reserved: [u16; 6],
    }

    /// `v4l2_pix_format_mplane`. The kernel declares it packed; every field is
    /// naturally aligned, so `repr(C)` gives the same 192-byte layout.
    #[repr(C)]
    #[derive(Clone, Copy, Default, Debug)]
    pub struct PixFormatMplane {
        pub width: u32,
        pub height: u32,
        pub pixelformat: u32,
        pub field: u32,
        pub colorspace: u32,
        pub plane_fmt: [PlanePixFormat; VIDEO_MAX_PLANES],
        pub num_planes: u8,
        pub flags: u8,
        pub ycbcr_enc: u8,
        pub quantization: u8,
        pub xfer_func: u8,
        reserved: [u8; 7],
    }

    #[repr(C)]
    union MplaneFormatUnion {
        pix_mp: PixFormatMplane,
        raw_data: [u8; 200],
        /// `v4l2_window` holds pointers, so the union is pointer-aligned.
        _align: usize,
    }

    /// `v4l2_format` viewed through its `pix_mp` member.
    #[repr(C)]
    struct MplaneFormat {
        typ: u32,
        fmt: MplaneFormatUnion,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union PlaneM {
        mem_offset: u32,
        userptr: usize,
        fd: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Plane {
        bytesused: u32,
        length: u32,
        m: PlaneM,
        data_offset: u32,
        reserved: [u32; 11],
    }

    impl Plane {
        fn zeroed() -> Self {
            // SAFETY: all-zero is a valid Plane.
            unsafe { zeroed() }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Fract {
        pub numerator: u32,
        pub denominator: u32,
    }

    /// `v4l2_captureparm` and `v4l2_outputparm` share this layout (the fifth
    /// word is `readbuffers` resp. `writebuffers`).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct StreamParmFields {
        capability: u32,
        mode: u32,
        timeperframe: Fract,
        extendedmode: u32,
        buffers: u32,
        reserved: [u32; 4],
    }

    #[repr(C)]
    union StreamParmUnion {
        fields: StreamParmFields,
        raw_data: [u8; 200],
    }

    #[repr(C)]
    struct StreamParm {
        typ: u32,
        parm: StreamParmUnion,
    }

    #[repr(C)]
    struct Control {
        id: u32,
        value: i32,
    }

    #[repr(C)]
    struct EncoderCmd {
        cmd: u32,
        flags: u32,
        raw: [u32; 8],
    }

    const _: () = {
        let wide = size_of::<usize>() == 8;
        assert!(size_of::<Capability>() == 104);
        assert!(size_of::<PlanePixFormat>() == 20);
        assert!(size_of::<PixFormatMplane>() == 192);
        assert!(std::mem::offset_of!(PixFormatMplane, num_planes) == 180);
        assert!(size_of::<MplaneFormat>() == size_of::<Format>());
        assert!(size_of::<MplaneFormat>() == if wide { 208 } else { 204 });
        assert!(size_of::<Plane>() == if wide { 64 } else { 60 });
        assert!(std::mem::offset_of!(Plane, m) == 8);
        assert!(std::mem::offset_of!(Plane, data_offset) == if wide { 16 } else { 12 });
        assert!(size_of::<StreamParm>() == 204);
        assert!(size_of::<Control>() == 8);
        assert!(size_of::<EncoderCmd>() == 40);
        assert!(std::mem::offset_of!(Buffer, timestamp) == if wide { 24 } else { 20 });
        assert!(std::mem::offset_of!(Buffer, m) == if wide { 64 } else { 52 });
        assert!(std::mem::offset_of!(Buffer, length) == if wide { 72 } else { 56 });
    };

    const fn ior(nr: u32, size: usize) -> u32 {
        ioc(IOC_READ, nr, size)
    }

    pub(super) const VIDIOC_QUERYCAP: u32 = ior(0, size_of::<Capability>());
    pub(super) const VIDIOC_G_FMT: u32 = iowr(4, size_of::<MplaneFormat>());
    pub(super) const VIDIOC_S_FMT_MPLANE: u32 = iowr(5, size_of::<MplaneFormat>());
    pub(super) const VIDIOC_G_PARM: u32 = iowr(21, size_of::<StreamParm>());
    pub(super) const VIDIOC_S_PARM: u32 = iowr(22, size_of::<StreamParm>());
    pub(super) const VIDIOC_G_CTRL: u32 = iowr(27, size_of::<Control>());
    pub(super) const VIDIOC_S_CTRL: u32 = iowr(28, size_of::<Control>());
    pub(super) const VIDIOC_ENCODER_CMD: u32 = iowr(77, size_of::<EncoderCmd>());
    pub(super) const VIDIOC_TRY_ENCODER_CMD: u32 = iowr(78, size_of::<EncoderCmd>());

    fn query_cap(fd: RawFd) -> io::Result<Capability> {
        // SAFETY: all-zero is a valid Capability.
        let mut cap: Capability = unsafe { zeroed() };
        // SAFETY: cap matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_QUERYCAP, &mut cap)? };
        Ok(cap)
    }

    fn get_ctrl(fd: RawFd, id: u32) -> io::Result<i32> {
        let mut c = Control { id, value: 0 };
        // SAFETY: c matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_G_CTRL, &mut c)? };
        Ok(c.value)
    }

    /// Sets a control and returns the value the driver kept (it may clamp).
    fn set_ctrl(fd: RawFd, id: u32, value: i32) -> io::Result<i32> {
        let mut c = Control { id, value };
        // SAFETY: c matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_S_CTRL, &mut c)? };
        Ok(c.value)
    }

    /// Sets the frame interval of queue `typ` to `1 / fps` and returns the
    /// frame rate the driver chose, as frames per second.
    fn set_frame_rate(fd: RawFd, typ: u32, fps: Fract) -> io::Result<Fract> {
        if fps.numerator == 0 || fps.denominator == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "frame rate must be a positive fraction",
            ));
        }
        // SAFETY: all-zero is a valid StreamParm.
        let mut p: StreamParm = unsafe { zeroed() };
        p.typ = typ;
        p.parm.fields.timeperframe = Fract {
            numerator: fps.denominator,
            denominator: fps.numerator,
        };
        // SAFETY: p matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_S_PARM, &mut p)? };
        // SAFETY: every member of the union is plain integers.
        let tpf = unsafe { p.parm.fields.timeperframe };
        Ok(Fract {
            numerator: tpf.denominator,
            denominator: tpf.numerator,
        })
    }

    fn encoder_cmd(fd: RawFd, cmd: u32) -> io::Result<()> {
        let mut c = EncoderCmd {
            cmd,
            flags: 0,
            raw: [0; 8],
        };
        // SAFETY: c matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_ENCODER_CMD, &mut c) }
    }

    fn set_mplane_format(fd: RawFd, typ: u32, pix: PixFormatMplane) -> io::Result<PixFormatMplane> {
        // SAFETY: all-zero is a valid MplaneFormat.
        let mut f: MplaneFormat = unsafe { zeroed() };
        f.typ = typ;
        f.fmt.pix_mp = pix;
        // SAFETY: f matches the ioctl's argument type.
        unsafe { xioctl(fd, VIDIOC_S_FMT_MPLANE, &mut f)? };
        // SAFETY: for an MPLANE type the driver fills `pix_mp`.
        Ok(unsafe { f.fmt.pix_mp })
    }

    /// The V4L2 ioctls for M2M devices are also useful on a plain [`Device`].
    impl Device {
        pub fn query_cap(&self) -> io::Result<Capability> {
            query_cap(self.fd())
        }

        pub fn control(&self, id: u32) -> io::Result<i32> {
            get_ctrl(self.fd(), id)
        }

        pub fn set_control(&self, id: u32, value: i32) -> io::Result<i32> {
            set_ctrl(self.fd(), id, value)
        }

        /// VIDIOC_S_PARM for the single-planar capture queue.
        pub fn set_frame_rate(&self, fps: Fract) -> io::Result<Fract> {
            set_frame_rate(self.fd(), BUF_TYPE_VIDEO_CAPTURE, fps)
        }
    }

    /// Checks that a node's capabilities describe a multi-planar M2M device
    /// with streaming I/O; a single-planar M2M device is reported as such.
    pub fn check_m2m_caps(caps: u32) -> Result<(), String> {
        let mplane = caps & CAP_VIDEO_M2M_MPLANE != 0
            || caps & (CAP_VIDEO_CAPTURE_MPLANE | CAP_VIDEO_OUTPUT_MPLANE)
                == (CAP_VIDEO_CAPTURE_MPLANE | CAP_VIDEO_OUTPUT_MPLANE);
        if !mplane {
            return Err(if caps & CAP_VIDEO_M2M != 0 {
                format!(
                    "single-planar M2M device (caps {caps:#010x}); only the multi-planar API is supported"
                )
            } else {
                format!("not a multi-planar memory-to-memory device (caps {caps:#010x})")
            });
        }
        if caps & CAP_STREAMING == 0 {
            return Err(format!("device has no streaming I/O (caps {caps:#010x})"));
        }
        Ok(())
    }

    /// The kernel's two-`long` timeval for a stream timestamp.
    fn to_timeval(t: Duration) -> io::Result<[libc::c_long; 2]> {
        let secs = libc::c_long::try_from(t.as_secs())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "timestamp out of range"))?;
        Ok([secs, t.subsec_micros() as libc::c_long])
    }

    fn from_timeval(tv: [libc::c_long; 2]) -> Duration {
        let secs = u64::try_from(tv[0]).unwrap_or(0);
        let usecs = u32::try_from(tv[1]).unwrap_or(0).min(999_999);
        Duration::new(secs, usecs * 1000)
    }

    /// A single-plane MPLANE `v4l2_buffer` whose `m.planes` points at `plane`.
    /// The caller keeps `plane` alive (and unmoved) across the ioctl.
    fn mplane_buffer(typ: u32, memory: u32, index: u32, plane: &mut Plane) -> Buffer {
        // SAFETY: all-zero is a valid Buffer.
        let mut buf: Buffer = unsafe { zeroed() };
        buf.index = index;
        buf.typ = typ;
        buf.memory = memory;
        buf.m.userptr = plane as *mut Plane as usize;
        buf.length = 1;
        buf
    }

    /// Waits up to `timeout` for `events`; returns the reported events, or 0 on timeout.
    fn wait(fd: RawFd, events: i16, timeout: Duration) -> io::Result<i16> {
        let mut pfd = libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        loop {
            // SAFETY: pfd is a valid pollfd array of length 1.
            #[cfg(not(test))]
            let r = unsafe { libc::poll(&mut pfd, 1, ms) };
            // In tests the FakeKernel answers for its own fd (see `fake`).
            #[cfg(test)]
            let r = match fake::poll(&mut pfd, ms) {
                Some(r) => r,
                // SAFETY: pfd is a valid pollfd array of length 1.
                None => unsafe { libc::poll(&mut pfd, 1, ms) },
            };
            if r >= 0 {
                return Ok(if r == 0 { 0 } else { pfd.revents });
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINTR) {
                return Err(err);
            }
        }
    }

    fn with_context(e: io::Error, what: &str) -> io::Error {
        io::Error::new(e.kind(), format!("{what}: {e}"))
    }

    /// How raw frames reach the encoder's OUTPUT queue.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum OutputMemory {
        /// Buffers allocated by the driver and mapped here; fill them with
        /// [`Encoder::queue_frame`] / [`Encoder::queue_frame_with`].
        Mmap,
        /// Frames arrive as dma-buf fds (e.g. from a camera) through
        /// [`Encoder::queue_dmabuf`]; no copy.
        Dmabuf,
    }

    #[derive(Clone, Debug)]
    pub struct EncoderConfig {
        pub width: u32,
        pub height: u32,
        /// Raw input format on the OUTPUT queue, [`PIX_FMT_YUV420`] by default.
        pub input: FourCC,
        /// Bytes per line of the input's first plane; 0 lets the driver choose
        /// (read it back from [`Encoder::output_format`]).
        pub stride: u32,
        /// Frames per second (numerator / denominator), set with VIDIOC_S_PARM
        /// on the OUTPUT queue; the encoder's rate control uses it.
        pub fps: Option<Fract>,
        pub bitrate: Option<u32>,
        pub bitrate_mode: Option<i32>,
        pub profile: Option<i32>,
        pub level: Option<i32>,
        /// Distance between I-frames (V4L2_CID_MPEG_VIDEO_H264_I_PERIOD).
        pub i_period: Option<u32>,
        /// Repeat SPS/PPS before every I-frame, so any keyframe starts a
        /// decodable stream.
        pub repeat_seq_header: Option<bool>,
        pub output_buffers: u32,
        pub capture_buffers: u32,
        pub output_memory: OutputMemory,
        /// Size of each coded (CAPTURE) buffer; 0 lets the driver choose.
        pub coded_buffer_size: u32,
    }

    impl Default for EncoderConfig {
        fn default() -> Self {
            Self {
                width: 640,
                height: 480,
                input: PIX_FMT_YUV420,
                stride: 0,
                fps: None,
                bitrate: None,
                bitrate_mode: None,
                profile: None,
                level: None,
                i_period: None,
                repeat_seq_header: None,
                output_buffers: 4,
                capture_buffers: 4,
                output_memory: OutputMemory::Mmap,
                coded_buffer_size: 0,
            }
        }
    }

    /// One encoded access unit, borrowed from the driver's buffer.
    pub struct Packet<'a> {
        pub data: &'a [u8],
        /// The timestamp of the raw frame it was encoded from.
        pub timestamp: Duration,
        pub keyframe: bool,
        pub sequence: u32,
        /// The driver flagged the buffer as possibly corrupt (V4L2_BUF_FLAG_ERROR).
        pub corrupt: bool,
    }

    /// What [`Encoder::next_packet`] found.
    #[derive(Debug, PartialEq, Eq)]
    pub enum Dequeued<R> {
        /// A packet was handed to the callback, which returned this.
        Packet(R),
        /// Nothing was ready within the timeout.
        Pending,
        /// The encoder drained after [`Encoder::stop`]; no more packets.
        Finished,
    }

    struct Mapping {
        ptr: *mut u8,
        len: usize,
    }

    /// A stateful V4L2 M2M H.264 encoder: raw frames go in on the OUTPUT
    /// queue, coded packets come out of the CAPTURE queue. Only the
    /// multi-planar API with single-plane formats (YU12/NV12 in one buffer,
    /// as bcm2835-codec exposes them) is supported.
    ///
    /// The node is opened non-blocking; call [`Encoder::next_packet`] between
    /// frames so the CAPTURE queue never runs dry, else queueing stalls.
    pub struct Encoder {
        file: File,
        cap: Capability,
        out_fmt: PixFormatMplane,
        cap_fmt: PixFormatMplane,
        out_memory: u32,
        out_count: u32,
        out_maps: Vec<Mapping>,
        out_free: Vec<u32>,
        cap_maps: Vec<Mapping>,
        out_requested: bool,
        cap_requested: bool,
        out_streaming: bool,
        cap_streaming: bool,
        stopping: bool,
        finished: bool,
    }

    // SAFETY: the mappings belong to this Encoder alone and are only touched
    // through `&mut self`; the fd and the driver buffers have no thread affinity.
    unsafe impl Send for Encoder {}

    impl Encoder {
        /// Opens `path`, checks that it is an M2M encoder, sets the formats,
        /// controls and frame rate from `cfg`, allocates and maps both queues
        /// and starts streaming.
        pub fn open(path: &str, cfg: &EncoderConfig) -> io::Result<Self> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(path)?;
            Self::from_file(file, cfg)
        }

        fn from_file(file: File, cfg: &EncoderConfig) -> io::Result<Self> {
            if cfg.width == 0 || cfg.height == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "encoder size must be non-zero",
                ));
            }
            let cap =
                query_cap(file.as_raw_fd()).map_err(|e| with_context(e, "VIDIOC_QUERYCAP"))?;
            check_m2m_caps(cap.caps())
                .map_err(|m| io::Error::new(io::ErrorKind::Unsupported, m))?;
            let mut enc = Encoder {
                file,
                cap,
                out_fmt: PixFormatMplane::default(),
                cap_fmt: PixFormatMplane::default(),
                out_memory: match cfg.output_memory {
                    OutputMemory::Mmap => MEMORY_MMAP,
                    OutputMemory::Dmabuf => MEMORY_DMABUF,
                },
                out_count: 0,
                out_maps: Vec::new(),
                out_free: Vec::new(),
                cap_maps: Vec::new(),
                out_requested: false,
                cap_requested: false,
                out_streaming: false,
                cap_streaming: false,
                stopping: false,
                finished: false,
            };
            enc.configure(cfg)?;
            enc.allocate(cfg)?;
            enc.stream_on()?;
            Ok(enc)
        }

        fn fd(&self) -> RawFd {
            self.file.as_raw_fd()
        }

        fn configure(&mut self, cfg: &EncoderConfig) -> io::Result<()> {
            let fd = self.fd();
            // Stateful encoder order: the coded format first, then the raw one.
            let mut coded = PixFormatMplane {
                width: cfg.width,
                height: cfg.height,
                pixelformat: PIX_FMT_H264.code(),
                field: FIELD_NONE,
                num_planes: 1,
                ..Default::default()
            };
            coded.plane_fmt[0].sizeimage = cfg.coded_buffer_size;
            self.cap_fmt = set_mplane_format(fd, BUF_TYPE_VIDEO_CAPTURE_MPLANE, coded)
                .map_err(|e| with_context(e, "VIDIOC_S_FMT (CAPTURE, H264)"))?;
            if self.cap_fmt.pixelformat != PIX_FMT_H264.code() {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!(
                        "encoder does not produce H264 (driver chose {})",
                        FourCC(self.cap_fmt.pixelformat.to_le_bytes())
                    ),
                ));
            }

            let mut raw = PixFormatMplane {
                width: cfg.width,
                height: cfg.height,
                pixelformat: cfg.input.code(),
                field: FIELD_NONE,
                num_planes: 1,
                ..Default::default()
            };
            raw.plane_fmt[0].bytesperline = cfg.stride;
            self.out_fmt = set_mplane_format(fd, BUF_TYPE_VIDEO_OUTPUT_MPLANE, raw)
                .map_err(|e| with_context(e, "VIDIOC_S_FMT (OUTPUT)"))?;
            let got = self.out_fmt;
            if got.pixelformat != cfg.input.code() {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!(
                        "encoder does not take {} input (driver chose {})",
                        cfg.input,
                        FourCC(got.pixelformat.to_le_bytes())
                    ),
                ));
            }
            if (got.width, got.height) != (cfg.width, cfg.height) {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!(
                        "encoder adjusted {}x{} to {}x{}",
                        cfg.width, cfg.height, got.width, got.height
                    ),
                ));
            }
            for (what, f) in [("OUTPUT", &self.out_fmt), ("CAPTURE", &self.cap_fmt)] {
                if f.num_planes != 1 {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        format!(
                            "{what} format uses {} planes; only single-plane formats are supported",
                            f.num_planes
                        ),
                    ));
                }
            }

            if let Some(fps) = cfg.fps {
                set_frame_rate(fd, BUF_TYPE_VIDEO_OUTPUT_MPLANE, fps)
                    .map_err(|e| with_context(e, "VIDIOC_S_PARM (OUTPUT)"))?;
            }

            let int = |v: u32, what: &str| {
                i32::try_from(v).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, format!("{what} {v} too large"))
                })
            };
            let mut ctrls: Vec<(&str, u32, i32)> = Vec::new();
            if let Some(m) = cfg.bitrate_mode {
                ctrls.push(("bitrate mode", CID_MPEG_VIDEO_BITRATE_MODE, m));
            }
            if let Some(b) = cfg.bitrate {
                ctrls.push(("bitrate", CID_MPEG_VIDEO_BITRATE, int(b, "bitrate")?));
            }
            if let Some(p) = cfg.profile {
                ctrls.push(("H264 profile", CID_MPEG_VIDEO_H264_PROFILE, p));
            }
            if let Some(l) = cfg.level {
                ctrls.push(("H264 level", CID_MPEG_VIDEO_H264_LEVEL, l));
            }
            if let Some(i) = cfg.i_period {
                ctrls.push((
                    "H264 I-period",
                    CID_MPEG_VIDEO_H264_I_PERIOD,
                    int(i, "I-period")?,
                ));
            }
            if let Some(r) = cfg.repeat_seq_header {
                ctrls.push((
                    "repeat sequence header",
                    CID_MPEG_VIDEO_REPEAT_SEQ_HEADER,
                    r as i32,
                ));
            }
            for (name, id, value) in ctrls {
                set_ctrl(fd, id, value)
                    .map_err(|e| with_context(e, &format!("VIDIOC_S_CTRL {name} = {value}")))?;
            }
            Ok(())
        }

        fn request(&mut self, typ: u32, memory: u32, count: u32) -> io::Result<u32> {
            let mut req = RequestBuffers {
                count,
                typ,
                memory,
                capabilities: 0,
                flags: 0,
                reserved: [0; 3],
            };
            // SAFETY: req matches the ioctl's argument type.
            unsafe { xioctl(self.fd(), VIDIOC_REQBUFS, &mut req)? };
            Ok(req.count)
        }

        /// QUERYBUF + mmap of buffer `index` of an MMAP queue.
        fn map(&self, typ: u32, index: u32) -> io::Result<Mapping> {
            let mut plane = Plane::zeroed();
            let mut buf = mplane_buffer(typ, MEMORY_MMAP, index, &mut plane);
            // SAFETY: buf matches the ioctl's argument type; `plane` outlives the call.
            unsafe { xioctl(self.fd(), VIDIOC_QUERYBUF, &mut buf)? };
            let len = plane.length as usize;
            // SAFETY: the driver reports a valid mmap offset for this plane.
            let p = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    self.fd(),
                    plane.m.mem_offset as libc::off_t,
                )
            };
            if p == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            Ok(Mapping {
                ptr: p as *mut u8,
                len,
            })
        }

        fn allocate(&mut self, cfg: &EncoderConfig) -> io::Result<()> {
            self.out_requested = true;
            let n = self
                .request(
                    BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                    self.out_memory,
                    cfg.output_buffers.max(1),
                )
                .map_err(|e| with_context(e, "VIDIOC_REQBUFS (OUTPUT)"))?;
            if n == 0 {
                return Err(io::Error::other("driver granted no OUTPUT buffers"));
            }
            self.out_count = n;
            if self.out_memory == MEMORY_MMAP {
                for i in 0..n {
                    let m = self
                        .map(BUF_TYPE_VIDEO_OUTPUT_MPLANE, i)
                        .map_err(|e| with_context(e, "mapping an OUTPUT buffer"))?;
                    self.out_maps.push(m);
                }
            }
            self.out_free = (0..n).rev().collect();

            self.cap_requested = true;
            let n = self
                .request(
                    BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    MEMORY_MMAP,
                    cfg.capture_buffers.max(1),
                )
                .map_err(|e| with_context(e, "VIDIOC_REQBUFS (CAPTURE)"))?;
            if n == 0 {
                return Err(io::Error::other("driver granted no CAPTURE buffers"));
            }
            for i in 0..n {
                let m = self
                    .map(BUF_TYPE_VIDEO_CAPTURE_MPLANE, i)
                    .map_err(|e| with_context(e, "mapping a CAPTURE buffer"))?;
                self.cap_maps.push(m);
                self.queue_capture(i)?;
            }
            Ok(())
        }

        fn queue_capture(&self, index: u32) -> io::Result<()> {
            let mut plane = Plane::zeroed();
            plane.length = self.cap_maps[index as usize].len as u32;
            let mut buf = mplane_buffer(
                BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                MEMORY_MMAP,
                index,
                &mut plane,
            );
            // SAFETY: buf matches the ioctl's argument type; `plane` outlives the call.
            unsafe { xioctl(self.fd(), VIDIOC_QBUF, &mut buf) }
                .map_err(|e| with_context(e, "VIDIOC_QBUF (CAPTURE)"))
        }

        fn stream_on(&mut self) -> io::Result<()> {
            for typ in [BUF_TYPE_VIDEO_CAPTURE_MPLANE, BUF_TYPE_VIDEO_OUTPUT_MPLANE] {
                let mut t = typ as i32;
                // SAFETY: STREAMON takes a pointer to the buffer type.
                unsafe { xioctl(self.fd(), VIDIOC_STREAMON, &mut t) }
                    .map_err(|e| with_context(e, "VIDIOC_STREAMON"))?;
                if typ == BUF_TYPE_VIDEO_OUTPUT_MPLANE {
                    self.out_streaming = true;
                } else {
                    self.cap_streaming = true;
                }
            }
            Ok(())
        }

        pub fn capability(&self) -> &Capability {
            &self.cap
        }

        /// The raw-frame format the driver accepted (stride in
        /// `plane_fmt[0].bytesperline`, frame size in `plane_fmt[0].sizeimage`).
        pub fn output_format(&self) -> &PixFormatMplane {
            &self.out_fmt
        }

        pub fn capture_format(&self) -> &PixFormatMplane {
            &self.cap_fmt
        }

        pub fn output_buffer_count(&self) -> u32 {
            self.out_count
        }

        /// OUTPUT buffers ready for a new frame right now (without reclaiming).
        pub fn free_output_buffers(&self) -> usize {
            self.out_free.len()
        }

        pub fn control(&self, id: u32) -> io::Result<i32> {
            get_ctrl(self.fd(), id)
        }

        /// Sets a control while streaming (e.g. [`CID_MPEG_VIDEO_FORCE_KEY_FRAME`]).
        pub fn set_control(&self, id: u32, value: i32) -> io::Result<i32> {
            set_ctrl(self.fd(), id, value)
        }

        /// Takes back OUTPUT buffers the encoder has consumed, without blocking.
        fn reclaim_output(&mut self) -> io::Result<()> {
            loop {
                let mut plane = Plane::zeroed();
                let mut buf =
                    mplane_buffer(BUF_TYPE_VIDEO_OUTPUT_MPLANE, self.out_memory, 0, &mut plane);
                // SAFETY: buf matches the ioctl's argument type; `plane` outlives the call.
                match unsafe { xioctl(self.fd(), VIDIOC_DQBUF, &mut buf) } {
                    Ok(()) => reclaim_index(&mut self.out_free, self.out_count, buf.index),
                    Err(e)
                        if matches!(e.raw_os_error(), Some(libc::EAGAIN) | Some(libc::EPIPE)) =>
                    {
                        return Ok(());
                    }
                    Err(e) => return Err(with_context(e, "VIDIOC_DQBUF (OUTPUT)")),
                }
            }
        }

        /// A free OUTPUT buffer index, waiting up to `timeout` for the encoder
        /// to hand one back.
        fn free_output(&mut self, timeout: Duration) -> io::Result<u32> {
            if self.stopping {
                return Err(io::Error::other("encoder is stopping; no more frames"));
            }
            self.reclaim_output()?;
            if self.out_free.is_empty() && wait(self.fd(), libc::POLLOUT, timeout)? != 0 {
                self.reclaim_output()?;
            }
            self.out_free.pop().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no free encoder input buffer (are packets being dequeued?)",
                )
            })
        }

        fn queue_output(
            &mut self,
            index: u32,
            mut plane: Plane,
            timestamp: Duration,
        ) -> io::Result<()> {
            let tv = match to_timeval(timestamp) {
                Ok(tv) => tv,
                Err(e) => {
                    self.out_free.push(index);
                    return Err(e);
                }
            };
            let mut buf = mplane_buffer(
                BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                self.out_memory,
                index,
                &mut plane,
            );
            buf.field = FIELD_NONE;
            buf.flags = BUF_FLAG_TIMESTAMP_COPY;
            buf.timestamp = tv;
            // SAFETY: buf matches the ioctl's argument type; `plane` outlives the call.
            if let Err(e) = unsafe { xioctl(self.fd(), VIDIOC_QBUF, &mut buf) } {
                self.out_free.push(index);
                return Err(with_context(e, "VIDIOC_QBUF (OUTPUT)"));
            }
            Ok(())
        }

        /// Queues one raw frame by letting `fill` write it into a free mapped
        /// OUTPUT buffer; `fill` returns the bytes it wrote. Waits up to
        /// `timeout` for a free buffer. MMAP output only.
        pub fn queue_frame_with(
            &mut self,
            timestamp: Duration,
            timeout: Duration,
            fill: impl FnOnce(&mut [u8]) -> usize,
        ) -> io::Result<()> {
            if self.out_memory != MEMORY_MMAP {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "encoder input uses DMABUF; use queue_dmabuf",
                ));
            }
            let index = self.free_output(timeout)?;
            let Mapping { ptr, len } = self.out_maps[index as usize];
            // SAFETY: the mapping is `len` bytes, stays valid until Drop, and this
            // buffer is not queued, so neither the driver nor anyone else uses it.
            let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
            let used = fill(dst);
            if used > len {
                self.out_free.push(index);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("frame of {used} bytes exceeds the {len}-byte input buffer"),
                ));
            }
            let mut plane = Plane::zeroed();
            plane.bytesused = used as u32;
            plane.length = len as u32;
            self.queue_output(index, plane, timestamp)
        }

        /// Copies one raw frame (laid out as [`Encoder::output_format`] says)
        /// into a free OUTPUT buffer and queues it.
        pub fn queue_frame(
            &mut self,
            frame: &[u8],
            timestamp: Duration,
            timeout: Duration,
        ) -> io::Result<()> {
            // An oversized frame is reported by queue_frame_with (used > len).
            self.queue_frame_with(timestamp, timeout, |dst| {
                if let Some(dst) = dst.get_mut(..frame.len()) {
                    dst.copy_from_slice(frame);
                }
                frame.len()
            })
        }

        /// Queues a raw frame held in a dma-buf (`bytesused` of `length` bytes).
        /// The caller must keep the dma-buf unchanged until the encoder has
        /// consumed it (it is reclaimed on later calls). DMABUF output only.
        pub fn queue_dmabuf(
            &mut self,
            fd: BorrowedFd<'_>,
            bytesused: u32,
            length: u32,
            timestamp: Duration,
            timeout: Duration,
        ) -> io::Result<()> {
            if self.out_memory != MEMORY_DMABUF {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "encoder input uses MMAP; use queue_frame",
                ));
            }
            if bytesused > length {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "bytesused exceeds the dma-buf length",
                ));
            }
            let index = self.free_output(timeout)?;
            let mut plane = Plane::zeroed();
            plane.bytesused = bytesused;
            plane.length = length;
            plane.m.fd = fd.as_raw_fd();
            self.queue_output(index, plane, timestamp)
        }

        /// Waits up to `timeout` for the next coded packet and hands it to `f`;
        /// the buffer goes back to the driver afterwards. Also reclaims
        /// consumed OUTPUT buffers.
        pub fn next_packet<R>(
            &mut self,
            timeout: Duration,
            f: impl FnOnce(Packet<'_>) -> R,
        ) -> io::Result<Dequeued<R>> {
            if self.finished {
                return Ok(Dequeued::Finished);
            }
            self.reclaim_output()?;
            let revents = wait(self.fd(), libc::POLLIN, timeout)?;
            if revents == 0 {
                return Ok(Dequeued::Pending);
            }
            let mut plane = Plane::zeroed();
            let mut buf = mplane_buffer(BUF_TYPE_VIDEO_CAPTURE_MPLANE, MEMORY_MMAP, 0, &mut plane);
            // SAFETY: buf matches the ioctl's argument type; `plane` outlives the call.
            match unsafe { xioctl(self.fd(), VIDIOC_DQBUF, &mut buf) } {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EPIPE) => {
                    // The last buffer was already dequeued.
                    self.finished = true;
                    return Ok(Dequeued::Finished);
                }
                Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => {
                    if revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                        return Err(io::Error::other(format!(
                            "encoder poll reported an error (revents {revents:#x})"
                        )));
                    }
                    return Ok(Dequeued::Pending);
                }
                Err(e) => return Err(with_context(e, "VIDIOC_DQBUF (CAPTURE)")),
            }
            let last = buf.flags & BUF_FLAG_LAST != 0;
            let span = packet_span(
                &self.cap_maps,
                buf.index,
                plane.bytesused,
                plane.data_offset,
            );
            let (p, start, end) = match span {
                Ok(s) => s,
                Err(e) => {
                    if !last {
                        // Hand the buffer back so the queue does not shrink.
                        // SAFETY: buf/plane still describe the buffer we dequeued.
                        let _ = unsafe { xioctl(self.fd(), VIDIOC_QBUF, &mut buf) };
                    }
                    return Err(e);
                }
            };
            if last {
                self.finished = true;
                if end == start {
                    return Ok(Dequeued::Finished);
                }
            }
            // SAFETY: packet_span checked start..end lies within this buffer's
            // mapping, which stays valid until munmap in Drop.
            let data = unsafe { std::slice::from_raw_parts(p.add(start), end - start) };
            let result = f(Packet {
                data,
                timestamp: from_timeval(buf.timestamp),
                keyframe: buf.flags & BUF_FLAG_KEYFRAME != 0,
                sequence: buf.sequence,
                corrupt: buf.flags & BUF_FLAG_ERROR != 0,
            });
            if !last {
                self.queue_capture(buf.index)?;
            }
            Ok(Dequeued::Packet(result))
        }

        /// Asks the encoder to finish (VIDIOC_ENCODER_CMD STOP): it encodes the
        /// frames already queued, then marks its last packet. No frames may be
        /// queued afterwards; read the rest with [`Encoder::next_packet`] until
        /// it says [`Dequeued::Finished`], or use [`Encoder::drain`].
        pub fn stop(&mut self) -> io::Result<()> {
            if self.stopping {
                return Ok(());
            }
            encoder_cmd(self.fd(), ENC_CMD_STOP)
                .map_err(|e| with_context(e, "VIDIOC_ENCODER_CMD STOP"))?;
            self.stopping = true;
            Ok(())
        }

        /// Stops the encoder and hands every remaining packet to `f`. Fails with
        /// `TimedOut` if no packet arrives for `timeout`.
        pub fn drain(
            &mut self,
            timeout: Duration,
            mut f: impl FnMut(Packet<'_>),
        ) -> io::Result<()> {
            self.stop()?;
            loop {
                match self.next_packet(timeout, &mut f)? {
                    Dequeued::Packet(()) => {}
                    Dequeued::Finished => return Ok(()),
                    Dequeued::Pending => {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "encoder did not finish draining",
                        ));
                    }
                }
            }
        }

        /// True once the last packet after [`Encoder::stop`] was dequeued.
        pub fn is_finished(&self) -> bool {
            self.finished
        }
    }

    /// Records a consumed OUTPUT buffer as free again, ignoring indices the
    /// driver should never return and ones already free.
    fn reclaim_index(free: &mut Vec<u32>, count: u32, index: u32) {
        if index < count && !free.contains(&index) {
            free.push(index);
        }
    }

    /// Bounds of a dequeued coded packet: the driver's `index` must name one of
    /// our mappings, and `data_offset..bytesused` is clamped into it.
    fn packet_span(
        maps: &[Mapping],
        index: u32,
        bytesused: u32,
        data_offset: u32,
    ) -> io::Result<(*mut u8, usize, usize)> {
        let m = usize::try_from(index)
            .ok()
            .and_then(|i| maps.get(i))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "encoder dequeued buffer {index}, but only {} are mapped",
                        maps.len()
                    ),
                )
            })?;
        let end = (bytesused as usize).min(m.len);
        let start = (data_offset as usize).min(end);
        Ok((m.ptr, start, end))
    }

    impl Drop for Encoder {
        fn drop(&mut self) {
            let fd = self.fd();
            for (on, typ) in [
                (self.out_streaming, BUF_TYPE_VIDEO_OUTPUT_MPLANE),
                (self.cap_streaming, BUF_TYPE_VIDEO_CAPTURE_MPLANE),
            ] {
                if on {
                    let mut t = typ as i32;
                    // SAFETY: STREAMOFF takes a pointer to the buffer type.
                    let _ = unsafe { xioctl(fd, VIDIOC_STREAMOFF, &mut t) };
                }
            }
            for m in self.out_maps.iter().chain(&self.cap_maps) {
                // SAFETY: each mapping came from mmap with exactly this length.
                unsafe { libc::munmap(m.ptr as *mut libc::c_void, m.len) };
            }
            // Release the driver's buffers so the next open can request its own.
            for (requested, typ, memory) in [
                (
                    self.out_requested,
                    BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                    self.out_memory,
                ),
                (
                    self.cap_requested,
                    BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    MEMORY_MMAP,
                ),
            ] {
                if requested {
                    let _ = self.request(typ, memory, 0);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::fd::AsFd;

        #[test]
        fn ioctl_numbers_match_the_kernel_headers() {
            // Values from <linux/videodev2.h>; none of these structs holds a
            // pointer or a long, so they are the same on 32-bit ARM and 64-bit.
            assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
            assert_eq!(VIDIOC_G_PARM, 0xc0cc_5615);
            assert_eq!(VIDIOC_S_PARM, 0xc0cc_5616);
            assert_eq!(VIDIOC_G_CTRL, 0xc008_561b);
            assert_eq!(VIDIOC_S_CTRL, 0xc008_561c);
            assert_eq!(VIDIOC_ENCODER_CMD, 0xc028_564d);
            assert_eq!(VIDIOC_TRY_ENCODER_CMD, 0xc028_564e);
            // v4l2_format embeds pointers (v4l2_window), so its size differs.
            if size_of::<usize>() == 8 {
                assert_eq!(VIDIOC_G_FMT, 0xc0d0_5604);
                assert_eq!(VIDIOC_S_FMT_MPLANE, 0xc0d0_5605);
            } else {
                assert_eq!(VIDIOC_G_FMT, 0xc0cc_5604);
                assert_eq!(VIDIOC_S_FMT_MPLANE, 0xc0cc_5605);
            }
            assert_eq!(VIDIOC_S_FMT_MPLANE, super::super::VIDIOC_S_FMT);
        }

        #[test]
        fn struct_sizes_match_the_kernel_headers() {
            let wide = size_of::<usize>() == 8;
            assert_eq!(size_of::<Capability>(), 104);
            assert_eq!(size_of::<PlanePixFormat>(), 20);
            assert_eq!(size_of::<PixFormatMplane>(), 192);
            assert_eq!(std::mem::offset_of!(PixFormatMplane, num_planes), 180);
            assert_eq!(size_of::<MplaneFormat>(), if wide { 208 } else { 204 });
            assert_eq!(size_of::<Plane>(), if wide { 64 } else { 60 });
            assert_eq!(
                std::mem::offset_of!(Plane, data_offset),
                if wide { 16 } else { 12 }
            );
            assert_eq!(size_of::<StreamParm>(), 204);
            assert_eq!(std::mem::offset_of!(StreamParm, parm), 4);
            assert_eq!(size_of::<Control>(), 8);
            assert_eq!(size_of::<EncoderCmd>(), 40);
            // Same v4l2_buffer as the capture path; m.planes sits where m.offset does.
            assert_eq!(std::mem::offset_of!(Buffer, m), if wide { 64 } else { 52 });
            assert_eq!(
                std::mem::offset_of!(Buffer, length),
                if wide { 72 } else { 56 }
            );
        }

        #[test]
        fn every_encoder_request_encodes_the_size_of_its_struct() {
            // F7 for the encoder's own requests (the capture ones are
            // checked in the parent module's tests).
            for (req, size, name) in [
                (VIDIOC_QUERYCAP, size_of::<Capability>(), "QUERYCAP"),
                (VIDIOC_G_FMT, size_of::<MplaneFormat>(), "G_FMT"),
                (VIDIOC_S_FMT_MPLANE, size_of::<MplaneFormat>(), "S_FMT"),
                (VIDIOC_G_PARM, size_of::<StreamParm>(), "G_PARM"),
                (VIDIOC_S_PARM, size_of::<StreamParm>(), "S_PARM"),
                (VIDIOC_G_CTRL, size_of::<Control>(), "G_CTRL"),
                (VIDIOC_S_CTRL, size_of::<Control>(), "S_CTRL"),
                (VIDIOC_ENCODER_CMD, size_of::<EncoderCmd>(), "ENCODER_CMD"),
                (
                    VIDIOC_TRY_ENCODER_CMD,
                    size_of::<EncoderCmd>(),
                    "TRY_ENCODER_CMD",
                ),
            ] {
                assert_eq!(ioc_size(req), size, "VIDIOC_{name}");
            }
        }

        #[test]
        fn peak_bitrate_control_id_matches_the_kernel_header() {
            // V4L2_CID_MPEG_VIDEO_BITRATE_PEAK = V4L2_CID_CODEC_BASE + 208.
            // The encoder never sets it, so the FakeKernel cannot see it; assert the
            // value (and its place next to BITRATE) directly.
            assert_eq!(CID_MPEG_VIDEO_BITRATE_PEAK, 0x0099_09d0);
            assert_eq!(CID_MPEG_VIDEO_BITRATE_PEAK, CID_MPEG_VIDEO_BITRATE + 1);
        }

        #[test]
        fn constants_match_the_kernel_headers() {
            assert_eq!(CAP_VIDEO_M2M_MPLANE, 0x4000);
            assert_eq!(CAP_VIDEO_M2M, 0x8000);
            assert_eq!(CAP_STREAMING, 0x0400_0000);
            assert_eq!(CAP_DEVICE_CAPS, 0x8000_0000);
            assert_eq!((BUF_TYPE_VIDEO_CAPTURE, BUF_TYPE_VIDEO_OUTPUT), (1, 2));
            assert_eq!(
                (BUF_TYPE_VIDEO_CAPTURE_MPLANE, BUF_TYPE_VIDEO_OUTPUT_MPLANE),
                (9, 10)
            );
            assert_eq!((MEMORY_MMAP, MEMORY_DMABUF), (1, 4));
            assert_eq!(BUF_FLAG_KEYFRAME, 0x8);
            assert_eq!(BUF_FLAG_ERROR, 0x40);
            assert_eq!(BUF_FLAG_LAST, 0x0010_0000);
            assert_eq!(BUF_FLAG_TIMESTAMP_COPY, 0x4000);
            assert_eq!(CID_MPEG_VIDEO_BITRATE_MODE, 0x0099_09ce);
            assert_eq!(CID_MPEG_VIDEO_BITRATE, 0x0099_09cf);
            assert_eq!(CID_MPEG_VIDEO_GOP_SIZE, 0x0099_09cb);
            assert_eq!(CID_MPEG_VIDEO_REPEAT_SEQ_HEADER, 0x0099_09e2);
            assert_eq!(CID_MPEG_VIDEO_FORCE_KEY_FRAME, 0x0099_09e5);
            assert_eq!(CID_MPEG_VIDEO_H264_MIN_QP, 0x0099_0a61);
            assert_eq!(CID_MPEG_VIDEO_H264_MAX_QP, 0x0099_0a62);
            assert_eq!(CID_MPEG_VIDEO_H264_I_PERIOD, 0x0099_0a66);
            assert_eq!(CID_MPEG_VIDEO_H264_LEVEL, 0x0099_0a67);
            assert_eq!(CID_MPEG_VIDEO_H264_PROFILE, 0x0099_0a6b);
            assert_eq!(BITRATE_MODE_CBR, 1);
            assert_eq!(
                (
                    H264_PROFILE_CONSTRAINED_BASELINE,
                    H264_PROFILE_MAIN,
                    H264_PROFILE_HIGH
                ),
                (1, 2, 4)
            );
            assert_eq!((H264_LEVEL_4_0, H264_LEVEL_4_2), (11, 13));
            assert_eq!((ENC_CMD_START, ENC_CMD_STOP), (0, 1));
            assert_eq!(PIX_FMT_H264.code(), 0x3436_3248);
            assert_eq!(PIX_FMT_YUV420.code(), 0x3231_5559);
            assert_eq!(PIX_FMT_NV12.code(), 0x3231_564e);
        }

        #[test]
        fn m2m_caps_are_checked() {
            // bcm2835-codec's encoder node: M2M_MPLANE | STREAMING (| EXT_PIX_FORMAT).
            assert!(check_m2m_caps(0x0420_4000).is_ok());
            assert!(
                check_m2m_caps(CAP_VIDEO_CAPTURE_MPLANE | CAP_VIDEO_OUTPUT_MPLANE | CAP_STREAMING)
                    .is_ok()
            );
            let single = check_m2m_caps(CAP_VIDEO_M2M | CAP_STREAMING).unwrap_err();
            assert!(single.contains("single-planar"), "{single}");
            let cam = check_m2m_caps(CAP_VIDEO_CAPTURE | CAP_STREAMING).unwrap_err();
            assert!(cam.contains("not a multi-planar"), "{cam}");
            let nostream = check_m2m_caps(CAP_VIDEO_M2M_MPLANE).unwrap_err();
            assert!(nostream.contains("streaming"), "{nostream}");
        }

        #[test]
        fn capability_prefers_device_caps() {
            // SAFETY: all-zero is a valid Capability.
            let mut c: Capability = unsafe { zeroed() };
            c.driver[..13].copy_from_slice(b"bcm2835-codec");
            c.capabilities = CAP_VIDEO_M2M_MPLANE | CAP_VIDEO_CAPTURE;
            assert_eq!(c.caps(), CAP_VIDEO_M2M_MPLANE | CAP_VIDEO_CAPTURE);
            c.capabilities |= CAP_DEVICE_CAPS;
            c.device_caps = CAP_VIDEO_M2M_MPLANE | CAP_STREAMING;
            assert_eq!(c.caps(), CAP_VIDEO_M2M_MPLANE | CAP_STREAMING);
            assert_eq!(c.driver(), "bcm2835-codec");
            assert_eq!(c.card(), "");
        }

        #[test]
        fn timestamps_round_trip_through_timeval() {
            let t = Duration::new(12, 345_678_000);
            let tv = to_timeval(t).unwrap();
            assert_eq!(tv, [12, 345_678]);
            assert_eq!(from_timeval(tv), t);
            // Sub-microsecond parts are dropped, as the kernel's timeval does.
            assert_eq!(
                from_timeval(to_timeval(Duration::new(1, 999)).unwrap()),
                Duration::from_secs(1)
            );
            // Garbage from a driver never panics.
            assert_eq!(from_timeval([-1, -5]), Duration::ZERO);
            assert_eq!(from_timeval([3, 5_000_000]), Duration::new(3, 999_999_000));
            if size_of::<libc::c_long>() == 4 {
                assert!(to_timeval(Duration::from_secs(1 << 40)).is_err());
            }
        }

        #[test]
        fn mplane_buffer_points_at_its_plane() {
            let mut plane = Plane::zeroed();
            let b = mplane_buffer(BUF_TYPE_VIDEO_OUTPUT_MPLANE, MEMORY_DMABUF, 2, &mut plane);
            assert_eq!((b.index, b.typ, b.memory, b.length), (2, 10, 4, 1));
            // SAFETY: userptr is the member mplane_buffer wrote.
            assert_eq!(unsafe { b.m.userptr }, &mut plane as *mut Plane as usize);
        }

        #[test]
        fn reclaimed_indices_are_bounded_and_unique() {
            let mut free = vec![1];
            reclaim_index(&mut free, 3, 0);
            reclaim_index(&mut free, 3, 0);
            reclaim_index(&mut free, 3, 1);
            reclaim_index(&mut free, 3, 3);
            reclaim_index(&mut free, 3, u32::MAX);
            assert_eq!(free, vec![1, 0]);
        }

        #[test]
        fn packet_span_rejects_unmapped_buffers_and_clamps() {
            let mut a = [0u8; 16];
            let maps = [Mapping {
                ptr: a.as_mut_ptr(),
                len: a.len(),
            }];
            let err = packet_span(&maps, 1, 4, 0).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert!(packet_span(&maps, u32::MAX, 4, 0).is_err());
            let (p, s, e) = packet_span(&maps, 0, 10, 2).unwrap();
            assert_eq!((p, s, e), (a.as_mut_ptr(), 2, 10));
            let (_, s, e) = packet_span(&maps, 0, 1000, 0).unwrap();
            assert_eq!((s, e), (0, 16));
            let (_, s, e) = packet_span(&maps, 0, 4, 9).unwrap();
            assert_eq!((s, e), (4, 4));
        }

        #[test]
        fn ioctls_on_a_non_v4l2_fd_fail_without_panicking() {
            let fd = File::open("/dev/null").unwrap();
            let raw = fd.as_raw_fd();
            assert_eq!(
                query_cap(raw).unwrap_err().raw_os_error(),
                Some(libc::ENOTTY)
            );
            assert!(get_ctrl(raw, CID_MPEG_VIDEO_BITRATE).is_err());
            assert!(set_ctrl(raw, CID_MPEG_VIDEO_BITRATE, 1_000_000).is_err());
            let fps = Fract {
                numerator: 30,
                denominator: 1,
            };
            assert!(set_frame_rate(raw, BUF_TYPE_VIDEO_OUTPUT_MPLANE, fps).is_err());
            assert!(encoder_cmd(raw, ENC_CMD_STOP).is_err());
            assert!(
                set_mplane_format(
                    raw,
                    BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                    PixFormatMplane::default()
                )
                .is_err()
            );
            let zero = Fract {
                numerator: 0,
                denominator: 1,
            };
            assert_eq!(
                set_frame_rate(raw, BUF_TYPE_VIDEO_OUTPUT_MPLANE, zero)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidInput
            );

            let dev = Device { file: fd };
            assert!(dev.query_cap().is_err());
            assert!(dev.control(CID_MPEG_VIDEO_BITRATE).is_err());
            assert!(dev.set_control(CID_MPEG_VIDEO_BITRATE, 1).is_err());
            assert!(dev.set_frame_rate(fps).is_err());
        }

        #[test]
        fn encoder_open_on_a_non_v4l2_node_is_a_clear_error() {
            let err = Encoder::open("/dev/null", &EncoderConfig::default())
                .err()
                .unwrap();
            assert_eq!(err.raw_os_error(), None);
            assert!(err.to_string().contains("VIDIOC_QUERYCAP"), "{err}");
            let err = Encoder::open("/dev/video-does-not-exist-999", &EncoderConfig::default())
                .err()
                .unwrap();
            assert_eq!(err.kind(), io::ErrorKind::NotFound);
            let bad = EncoderConfig {
                width: 0,
                ..Default::default()
            };
            let err = Encoder::open("/dev/null", &bad).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        }

        /// An Encoder over /dev/null: every ioctl on it fails with ENOTTY, no
        /// buffers are mapped and nothing is streaming, so Drop is a no-op.
        fn fake_encoder(memory: u32) -> Encoder {
            Encoder {
                file: File::open("/dev/null").unwrap(),
                // SAFETY: all-zero is a valid Capability.
                cap: unsafe { zeroed() },
                out_fmt: PixFormatMplane::default(),
                cap_fmt: PixFormatMplane::default(),
                out_memory: memory,
                out_count: 4,
                out_maps: Vec::new(),
                out_free: vec![3, 2, 1, 0],
                cap_maps: Vec::new(),
                out_requested: false,
                cap_requested: false,
                out_streaming: false,
                cap_streaming: false,
                stopping: false,
                finished: false,
            }
        }

        #[test]
        fn c_string_stops_at_the_first_nul_and_survives_bad_bytes() {
            assert_eq!(c_string(b""), "");
            assert_eq!(c_string(b"\0abc"), "");
            assert_eq!(c_string(b"uvc\0video\0\0"), "uvc");
            // A field filled to the brim has no terminator.
            assert_eq!(c_string(b"0123456789abcdef"), "0123456789abcdef");
            // Non-UTF-8 bytes become U+FFFD instead of failing, with or without NUL.
            assert_eq!(c_string(b"a\xffb\0zz"), "a\u{fffd}b");
            assert_eq!(c_string(b"a\xffb"), "a\u{fffd}b");
        }

        #[test]
        fn capability_names_use_the_whole_fixed_field() {
            // SAFETY: all-zero is a valid Capability.
            let mut c: Capability = unsafe { zeroed() };
            c.driver = [b'd'; 16];
            c.card = [b'c'; 32];
            assert_eq!(c.driver(), "d".repeat(16));
            assert_eq!(c.card(), "c".repeat(32));
            c.card[5] = 0;
            c.card[6] = b'x';
            assert_eq!(c.card(), "ccccc");
            c.driver[0] = 0xe3; // truncated multi-byte sequence
            assert!(c.driver().starts_with('\u{fffd}'));
        }

        #[test]
        fn capability_without_the_device_caps_flag_ignores_that_field() {
            // SAFETY: all-zero is a valid Capability.
            let mut c: Capability = unsafe { zeroed() };
            c.capabilities = CAP_STREAMING;
            c.device_caps = CAP_VIDEO_M2M_MPLANE;
            assert_eq!(c.caps(), CAP_STREAMING);
            // The flag selects device_caps even when that is empty.
            c.capabilities |= CAP_DEVICE_CAPS;
            c.device_caps = 0;
            assert_eq!(c.caps(), 0);
        }

        #[test]
        fn check_m2m_caps_over_every_combination_of_the_relevant_bits() {
            let bits = [
                CAP_VIDEO_CAPTURE_MPLANE,
                CAP_VIDEO_OUTPUT_MPLANE,
                CAP_VIDEO_M2M_MPLANE,
                CAP_VIDEO_M2M,
                CAP_STREAMING,
                CAP_VIDEO_CAPTURE,
            ];
            for n in 0..(1u32 << bits.len()) {
                let caps = bits
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| n & (1 << i) != 0)
                    .fold(0, |a, (_, b)| a | b);
                let mplane = caps & CAP_VIDEO_M2M_MPLANE != 0
                    || (caps & CAP_VIDEO_CAPTURE_MPLANE != 0
                        && caps & CAP_VIDEO_OUTPUT_MPLANE != 0);
                let r = check_m2m_caps(caps);
                let hex = format!("{caps:#010x}");
                match (mplane, caps & CAP_STREAMING != 0) {
                    (true, true) => assert!(r.is_ok(), "{hex}"),
                    (true, false) => {
                        let m = r.unwrap_err();
                        assert!(m.contains("no streaming") && m.contains(&hex), "{m}");
                    }
                    (false, _) if caps & CAP_VIDEO_M2M != 0 => {
                        let m = r.unwrap_err();
                        assert!(m.starts_with("single-planar") && m.contains(&hex), "{m}");
                    }
                    (false, _) => {
                        let m = r.unwrap_err();
                        assert!(
                            m.starts_with("not a multi-planar") && m.contains(&hex),
                            "{m}"
                        );
                    }
                }
            }
            // Only one of the two MPLANE queues is not enough.
            assert!(check_m2m_caps(CAP_VIDEO_OUTPUT_MPLANE | CAP_STREAMING).is_err());
            assert!(check_m2m_caps(0).is_err());
        }

        #[test]
        fn to_timeval_splits_seconds_and_whole_microseconds() {
            assert_eq!(to_timeval(Duration::ZERO).unwrap(), [0, 0]);
            assert_eq!(to_timeval(Duration::from_nanos(999)).unwrap(), [0, 0]);
            assert_eq!(to_timeval(Duration::from_nanos(1_999)).unwrap(), [0, 1]);
            assert_eq!(
                to_timeval(Duration::new(5, 999_999_999)).unwrap(),
                [5, 999_999]
            );
            let max = libc::c_long::MAX;
            assert_eq!(
                to_timeval(Duration::from_secs(max as u64)).unwrap(),
                [max, 0]
            );
        }

        #[test]
        fn to_timeval_rejects_a_duration_too_large_for_a_long() {
            let err = to_timeval(Duration::MAX).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            let over = Duration::from_secs(libc::c_long::MAX as u64 + 1);
            assert!(to_timeval(over).is_err());
        }

        #[test]
        fn from_timeval_clamps_each_field_on_its_own() {
            assert_eq!(from_timeval([0, 0]), Duration::ZERO);
            assert_eq!(from_timeval([7, -1]), Duration::from_secs(7));
            assert_eq!(from_timeval([-7, 250]), Duration::from_micros(250));
            assert_eq!(
                from_timeval([libc::c_long::MAX, libc::c_long::MAX]),
                // A microsecond count that does not fit a u32 is garbage -> 0;
                // one that fits but is >= 1e6 clamps to 999_999. c_long::MAX
                // does not fit a u32 on 64-bit, but does on 32-bit.
                Duration::new(
                    libc::c_long::MAX as u64,
                    if u32::try_from(libc::c_long::MAX).is_ok() {
                        999_999_000
                    } else {
                        0
                    }
                )
            );
            assert_eq!(
                from_timeval([libc::c_long::MIN, libc::c_long::MIN]),
                Duration::ZERO
            );
            assert_eq!(from_timeval([1, 999_999]), Duration::new(1, 999_999_000));
            assert_eq!(from_timeval([1, 1_000_000]), Duration::new(1, 999_999_000));
        }

        #[test]
        fn with_context_keeps_the_kind_and_prefixes_the_message() {
            let e = with_context(io::Error::from_raw_os_error(libc::ENOENT), "VIDIOC_X");
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
            let m = e.to_string();
            assert!(m.starts_with("VIDIOC_X: "), "{m}");
            let e = with_context(io::Error::new(io::ErrorKind::TimedOut, "slow"), "a: b");
            assert_eq!(e.kind(), io::ErrorKind::TimedOut);
            assert_eq!(e.to_string(), "a: b: slow");
            // The raw errno is not kept, only the kind.
            assert_eq!(e.raw_os_error(), None);
        }

        #[test]
        fn encoder_config_defaults_are_the_documented_ones() {
            let c = EncoderConfig::default();
            assert_eq!((c.width, c.height), (640, 480));
            assert_eq!(c.input, PIX_FMT_YUV420);
            assert_eq!((c.stride, c.coded_buffer_size), (0, 0));
            assert_eq!((c.output_buffers, c.capture_buffers), (4, 4));
            assert_eq!(c.output_memory, OutputMemory::Mmap);
            assert!(c.fps.is_none() && c.bitrate.is_none() && c.bitrate_mode.is_none());
            assert!(c.profile.is_none() && c.level.is_none() && c.i_period.is_none());
            assert!(c.repeat_seq_header.is_none());
        }

        #[test]
        fn encoder_config_rejects_zero_height_and_oversized_controls_before_ioctls() {
            let bad = EncoderConfig {
                height: 0,
                ..Default::default()
            };
            let err = Encoder::open("/dev/null", &bad).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert!(err.to_string().contains("non-zero"), "{err}");
        }

        #[test]
        fn a_new_encoder_reports_its_buffer_bookkeeping() {
            let enc = fake_encoder(MEMORY_MMAP);
            assert_eq!(enc.output_buffer_count(), 4);
            assert_eq!(enc.free_output_buffers(), 4);
            assert!(!enc.is_finished());
            assert_eq!(enc.capability().caps(), 0);
        }

        #[test]
        fn free_output_refuses_while_stopping_and_keeps_the_free_list() {
            let mut enc = fake_encoder(MEMORY_MMAP);
            enc.stopping = true;
            let err = enc.free_output(Duration::ZERO).unwrap_err();
            assert!(err.to_string().contains("stopping"), "{err}");
            assert_eq!(enc.free_output_buffers(), 4);
        }

        #[test]
        fn reclaim_output_reports_a_failing_dqbuf_with_context() {
            let mut enc = fake_encoder(MEMORY_MMAP);
            let err = enc.reclaim_output().unwrap_err();
            assert!(err.to_string().contains("VIDIOC_DQBUF (OUTPUT)"), "{err}");
            // A hard error neither adds nor drops buffers.
            assert_eq!(enc.free_output_buffers(), 4);
            let err = enc.free_output(Duration::ZERO).unwrap_err();
            assert!(err.to_string().contains("VIDIOC_DQBUF (OUTPUT)"), "{err}");
        }

        #[test]
        fn queue_output_returns_the_buffer_on_a_bad_timestamp_or_a_failed_qbuf() {
            let mut enc = fake_encoder(MEMORY_MMAP);
            enc.out_free.clear();
            let err = enc
                .queue_output(2, Plane::zeroed(), Duration::MAX)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(enc.out_free, vec![2]);
            let err = enc
                .queue_output(1, Plane::zeroed(), Duration::from_millis(40))
                .unwrap_err();
            assert!(err.to_string().contains("VIDIOC_QBUF (OUTPUT)"), "{err}");
            assert_eq!(enc.out_free, vec![2, 1]);
        }

        #[test]
        fn queue_calls_for_the_wrong_memory_type_fail_before_touching_buffers() {
            let mut mmap = fake_encoder(MEMORY_MMAP);
            let null = File::open("/dev/null").unwrap();
            let err = mmap
                .queue_dmabuf(null.as_fd(), 1, 2, Duration::ZERO, Duration::ZERO)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(mmap.free_output_buffers(), 4);

            let mut dma = fake_encoder(MEMORY_DMABUF);
            let err = dma
                .queue_frame(&[0; 4], Duration::ZERO, Duration::ZERO)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            let err = dma
                .queue_frame_with(Duration::ZERO, Duration::ZERO, |_| 0)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            // bytesused beyond the length is refused before a buffer is taken.
            let err = dma
                .queue_dmabuf(null.as_fd(), 9, 8, Duration::ZERO, Duration::ZERO)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(dma.free_output_buffers(), 4);
        }

        #[test]
        fn a_finished_or_stopping_encoder_makes_no_ioctls() {
            let mut enc = fake_encoder(MEMORY_MMAP);
            // stop() would fail on /dev/null, so a stopping encoder must return early.
            enc.stopping = true;
            assert!(enc.stop().is_ok());
            enc.finished = true;
            assert!(enc.is_finished());
            let r = enc.next_packet(Duration::ZERO, |_| 1).unwrap();
            assert_eq!(r, Dequeued::Finished);
            let mut seen = 0;
            enc.drain(Duration::ZERO, |_| seen += 1).unwrap();
            assert_eq!(seen, 0);
        }

        #[test]
        fn stop_on_a_non_encoder_fails_without_marking_the_encoder_stopping() {
            let mut enc = fake_encoder(MEMORY_MMAP);
            let err = enc.stop().unwrap_err();
            assert!(err.to_string().contains("ENCODER_CMD STOP"), "{err}");
            assert!(!enc.stopping);
            assert!(enc.drain(Duration::ZERO, |_| {}).is_err());
        }

        #[test]
        fn packet_span_handles_empty_and_zero_length_mappings() {
            assert!(packet_span(&[], 0, 0, 0).is_err());
            let mut a = [0u8; 8];
            let maps = [
                Mapping {
                    ptr: a.as_mut_ptr(),
                    len: 0,
                },
                Mapping {
                    ptr: a.as_mut_ptr(),
                    len: 8,
                },
            ];
            let (_, s, e) = packet_span(&maps, 0, 100, 100).unwrap();
            assert_eq!((s, e), (0, 0));
            let (_, s, e) = packet_span(&maps, 1, 0, 5).unwrap();
            assert_eq!((s, e), (0, 0));
            let (_, s, e) = packet_span(&maps, 1, u32::MAX, u32::MAX).unwrap();
            assert_eq!((s, e), (8, 8));
        }

        #[test]
        fn reclaim_index_accepts_every_index_below_the_count_exactly_once() {
            let mut free = Vec::new();
            for i in (0..4).chain(0..4) {
                reclaim_index(&mut free, 4, i);
            }
            assert_eq!(free, vec![0, 1, 2, 3]);
            reclaim_index(&mut free, 0, 0);
            assert_eq!(free.len(), 4);
        }

        // --- Encoder on the FakeKernel (see `fake`) ---

        use fake::{FakeKernel, call};

        const OUT: u32 = BUF_TYPE_VIDEO_OUTPUT_MPLANE;
        const CAP: u32 = BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        const SECOND: Duration = Duration::from_secs(1);

        /// A 16x16 YU12 encoder (384-byte frames, 4096-byte coded buffers,
        /// two buffers per queue) on the fake, with the log of its setup dropped.
        fn small_encoder(kernel: &FakeKernel) -> Encoder {
            let cfg = EncoderConfig {
                width: 16,
                height: 16,
                output_buffers: 2,
                capture_buffers: 2,
                coded_buffer_size: 4096,
                ..Default::default()
            };
            let enc = Encoder::from_file(kernel.file(), &cfg).unwrap();
            kernel.take_log();
            enc
        }

        #[test]
        fn fake_kernel_open_sets_formats_controls_and_buffers_then_streams() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                fps: Some(Fract {
                    numerator: 30,
                    denominator: 1,
                }),
                bitrate: Some(1_000_000),
                output_buffers: 2,
                capture_buffers: 2,
                ..Default::default()
            };
            let enc = Encoder::open(&kernel.path(), &cfg).unwrap();
            assert_eq!(
                kernel.take_log(),
                [
                    call("QUERYCAP", 0, 0, 0),
                    call("S_FMT", CAP, PIX_FMT_H264.code(), 0),
                    call("S_FMT", OUT, PIX_FMT_YUV420.code(), 0),
                    call("S_PARM", OUT, 1, 30),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE, 1_000_000),
                    call("REQBUFS", OUT, MEMORY_MMAP, 2),
                    call("QUERYBUF", OUT, 0, 0),
                    call("QUERYBUF", OUT, 1, 0),
                    call("REQBUFS", CAP, MEMORY_MMAP, 2),
                    call("QUERYBUF", CAP, 0, 0),
                    call("QBUF", CAP, 0, 0),
                    call("QUERYBUF", CAP, 1, 0),
                    call("QBUF", CAP, 1, 0),
                    call("STREAMON", CAP, 0, 0),
                    call("STREAMON", OUT, 0, 0),
                ]
            );
            assert!(
                kernel.with(|k| k.nonblocking),
                "the node is opened O_NONBLOCK"
            );
            assert_eq!(kernel.with(|k| k.streaming()), (true, true));
            assert_eq!(enc.capability().driver(), "fake-m2m");
            assert_eq!(enc.output_format().plane_fmt[0].bytesperline, 640);
            assert_eq!(
                enc.output_format().plane_fmt[0].sizeimage,
                640 * 480 * 3 / 2
            );
            assert_eq!(
                enc.capture_format().plane_fmt[0].sizeimage,
                fake::DEFAULT_CODED_SIZE
            );
            assert_eq!(enc.output_buffer_count(), 2);
            assert_eq!(enc.free_output_buffers(), 2);
            assert_eq!(enc.control(CID_MPEG_VIDEO_BITRATE).unwrap(), 1_000_000);
            // The encoder mapped exactly the ranges QUERYBUF reported.
            let lens = |maps: &[Mapping]| maps.iter().map(|m| m.len as u32).collect::<Vec<_>>();
            assert_eq!(lens(&enc.out_maps), [460_800, 460_800]);
            assert_eq!(lens(&enc.cap_maps), [65536, 65536]);
            for (typ, maps) in [(OUT, &enc.out_maps), (CAP, &enc.cap_maps)] {
                let reported = kernel.with(|k| k.buffers(typ));
                assert_eq!(reported.iter().map(|b| b.1).collect::<Vec<_>>(), lens(maps));
            }
        }

        #[test]
        fn fake_kernel_round_trip_one_frame_in_one_packet_out_then_drain_and_drop() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let frame: Vec<u8> = (0..384u32).map(|i| (i * 7) as u8).collect();
            let stamp = Duration::new(3, 250_000_000);

            enc.queue_frame(&frame, stamp, SECOND).unwrap();
            assert_eq!(enc.free_output_buffers(), 1);
            assert_eq!(
                kernel.take_log(),
                [call("DQBUF", OUT, 0, 0), call("QBUF", OUT, 0, 384)]
            );

            // The frame went out through the OUTPUT mapping and the packet
            // comes back through the CAPTURE mapping: both are the real mmap.
            let got = enc
                .next_packet(SECOND, |p| {
                    (
                        p.data.to_vec(),
                        p.timestamp,
                        p.keyframe,
                        p.sequence,
                        p.corrupt,
                    )
                })
                .unwrap();
            assert_eq!(got, Dequeued::Packet((frame, stamp, true, 0, false)));
            assert_eq!(enc.free_output_buffers(), 2);
            assert_eq!(
                kernel.take_log(),
                [
                    call("DQBUF", OUT, 0, 0),
                    call("DQBUF", OUT, 0, 0),
                    call("poll", 0, libc::POLLIN as u32, 1000),
                    call("DQBUF", CAP, 0, 0),
                    call("QBUF", CAP, 0, 0),
                ]
            );

            let mut packets = 0;
            enc.drain(SECOND, |_| packets += 1).unwrap();
            assert_eq!(packets, 0);
            assert!(enc.is_finished());
            assert_eq!(
                kernel.take_log(),
                [
                    call("ENCODER_CMD", 0, ENC_CMD_STOP, 0),
                    call("DQBUF", OUT, 0, 0),
                    call("poll", 0, libc::POLLIN as u32, 1000),
                    call("DQBUF", CAP, 0, 0),
                ]
            );

            drop(enc);
            assert_eq!(
                kernel.take_log(),
                [
                    call("STREAMOFF", OUT, 0, 0),
                    call("STREAMOFF", CAP, 0, 0),
                    call("REQBUFS", OUT, MEMORY_MMAP, 0),
                    call("REQBUFS", CAP, MEMORY_MMAP, 0),
                ]
            );
            assert_eq!(kernel.with(|k| k.streaming()), (false, false));
        }

        #[test]
        fn fake_kernel_scripted_errnos_and_poll_results_reach_the_encoder() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let frame = [0x5a_u8; 384];

            // A failing ioctl comes back as that OS error, with context.
            kernel.with(|k| k.fail("QBUF", OUT, 0, libc::ENOMEM));
            let err = enc.queue_frame(&frame, SECOND, SECOND).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::OutOfMemory);
            assert!(
                err.to_string().starts_with("VIDIOC_QBUF (OUTPUT): "),
                "{err}"
            );
            assert_eq!(enc.free_output_buffers(), 2);
            enc.queue_frame(&frame, SECOND, SECOND).unwrap();

            // A scripted poll timeout hides the packet that is ready.
            kernel.with(|k| k.polls.push_back(Ok(0)));
            assert_eq!(enc.next_packet(SECOND, |_| ()).unwrap(), Dequeued::Pending);

            // EINTR from poll and from the ioctl is retried by the real loops
            // in wait and xioctl, not by the fake.
            kernel.take_log();
            kernel.with(|k| {
                k.polls.push_back(Err(libc::EINTR));
                k.fail("DQBUF", CAP, 0, libc::EINTR);
            });
            let got = enc.next_packet(SECOND, |p| p.data.len()).unwrap();
            assert_eq!(got, Dequeued::Packet(384));
            let log = kernel.take_log();
            assert_eq!(log.iter().filter(|c| c.name == "poll").count(), 2);
            assert_eq!(
                log.iter()
                    .filter(|c| **c == call("DQBUF", CAP, 0, 0))
                    .count(),
                2
            );

            // Any other poll error is the caller's.
            kernel.with(|k| k.polls.push_back(Err(libc::ENOMEM)));
            let err = enc.next_packet(SECOND, |_| ()).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::ENOMEM));
        }

        // --- Encoder run half: queue, dequeue, wait, stop, drain ---

        /// Frames 0..n of `len` bytes each, distinct per frame.
        fn frame_of(len: usize, seed: u8) -> Vec<u8> {
            (0..len).map(|i| (i as u8).wrapping_add(seed)).collect()
        }

        #[test]
        fn set_control_returns_the_value_the_driver_took_and_logs_the_call() {
            let kernel = FakeKernel::install();
            let enc = small_encoder(&kernel);
            assert_eq!(enc.set_control(CID_MPEG_VIDEO_BITRATE, 7).unwrap(), 7);
            assert_eq!(
                kernel.take_log(),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE, 7)]
            );
            assert_eq!(enc.control(CID_MPEG_VIDEO_BITRATE).unwrap(), 7);
            kernel.with(|k| k.fail("S_CTRL", 0, 0, libc::EBUSY));
            kernel.take_log();
            let err = enc.set_control(CID_MPEG_VIDEO_BITRATE, 9).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::EBUSY));
        }

        #[test]
        fn free_output_reclaims_again_after_the_wait_reports_a_free_buffer() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let frame = frame_of(384, 1);
            // Two frames in flight, then encoded; no free buffer is left yet.
            kernel.with(|k| k.encode = false);
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            assert_eq!(enc.free_output_buffers(), 0);
            kernel.with(|k| k.resume());
            kernel.take_log();
            // The first DQBUF finds nothing (EAGAIN), the poll then says
            // POLLOUT, and the second reclaim finds the consumed buffers.
            kernel.with(|k| k.fail("DQBUF", OUT, 0, libc::EAGAIN));
            let idx = enc.free_output(SECOND).unwrap();
            assert!(idx < 2);
            assert_eq!(names(&kernel.take_log())[..3], ["DQBUF", "poll", "DQBUF"]);
            kernel.with(|k| k.clear_failures());
        }

        #[test]
        fn free_output_times_out_without_a_second_reclaim_when_the_wait_times_out() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let frame = frame_of(384, 1);
            kernel.with(|k| k.encode = false);
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            kernel.take_log();
            let err = enc.free_output(Duration::from_millis(5)).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::TimedOut);
            assert_eq!(names(&kernel.take_log()), ["DQBUF", "poll"]);
        }

        #[test]
        fn queue_frame_takes_a_short_frame_and_refuses_one_longer_than_the_buffer() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let short = frame_of(100, 3);
            enc.queue_frame(&short, Duration::ZERO, SECOND).unwrap();
            assert_eq!(
                only(&kernel.take_log(), "QBUF"),
                [call("QBUF", OUT, 0, 100)]
            );
            // The buffer is exactly 384 bytes: that fits, one more does not.
            let exact = frame_of(384, 5);
            enc.queue_frame(&exact, Duration::ZERO, SECOND).unwrap();
            let err = enc
                .queue_frame(&frame_of(385, 0), Duration::ZERO, SECOND)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert!(err.to_string().contains("385"), "{err}");
            // The buffer taken for it is given back.
            assert_eq!(enc.free_output_buffers(), 2);
        }

        #[test]
        fn queue_dmabuf_accepts_bytesused_equal_to_the_length() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                output_memory: OutputMemory::Dmabuf,
                ..setup_cfg()
            };
            let mut enc = open_on(&kernel, &cfg).unwrap();
            kernel.take_log();
            let fd = kernel.file();
            enc.queue_dmabuf(fd.as_fd(), 64, 64, Duration::ZERO, SECOND)
                .unwrap();
            assert_eq!(only(&kernel.take_log(), "QBUF"), [call("QBUF", OUT, 0, 64)]);
            let err = enc
                .queue_dmabuf(fd.as_fd(), 65, 64, Duration::ZERO, SECOND)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert!(kernel.take_log().is_empty());
        }

        #[test]
        fn next_packet_treats_epipe_as_the_end_and_other_errors_as_failures() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            // EAGAIN with a plain POLLIN is "nothing yet", not the end.
            kernel.with(|k| k.polls.push_back(Ok(libc::POLLIN)));
            assert_eq!(enc.next_packet(SECOND, |_| ()).unwrap(), Dequeued::Pending);
            assert!(!enc.is_finished());
            // Any other errno is an error with context, and not the end.
            kernel.with(|k| {
                k.polls.push_back(Ok(libc::POLLIN));
                k.fail("DQBUF", CAP, 1, libc::EIO);
            });
            let err = enc.next_packet(SECOND, |_| ()).unwrap_err();
            assert!(
                err.to_string().starts_with("VIDIOC_DQBUF (CAPTURE): "),
                "{err}"
            );
            assert_eq!(err.raw_os_error(), None);
            assert!(has_os(&err, libc::EIO));
            assert!(!enc.is_finished());
            // EPIPE: the last buffer was already taken.
            kernel.with(|k| {
                k.clear_failures();
                k.polls.push_back(Ok(libc::POLLIN));
            });
            kernel.take_log();
            kernel.with(|k| k.fail("DQBUF", CAP, 0, libc::EPIPE));
            assert_eq!(enc.next_packet(SECOND, |_| ()).unwrap(), Dequeued::Finished);
            assert!(enc.is_finished());
        }

        #[test]
        fn next_packet_reports_a_poll_error_or_hangup_only_when_nothing_can_be_dequeued() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            for flag in [libc::POLLERR, libc::POLLHUP] {
                kernel.with(|k| k.polls.push_back(Ok(flag)));
                let err = enc.next_packet(SECOND, |_| ()).unwrap_err();
                assert!(err.to_string().contains("poll reported an error"), "{err}");
                assert!(err.to_string().contains(&format!("{flag:#x}")), "{err}");
            }
            kernel.with(|k| k.polls.push_back(Ok(libc::POLLIN | libc::POLLERR)));
            assert!(enc.next_packet(SECOND, |_| ()).is_err());
            kernel.with(|k| k.polls.push_back(Ok(libc::POLLIN | libc::POLLHUP)));
            assert!(enc.next_packet(SECOND, |_| ()).is_err());
            // Other bits (POLLOUT) are not an error.
            kernel.with(|k| k.polls.push_back(Ok(libc::POLLOUT)));
            assert_eq!(enc.next_packet(SECOND, |_| ()).unwrap(), Dequeued::Pending);
            // With data to read the error bits do not matter: the packet goes out.
            let frame = frame_of(384, 9);
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            kernel.with(|k| k.polls.push_back(Ok(libc::POLLIN | libc::POLLHUP)));
            let got = enc.next_packet(SECOND, |p| p.data.len()).unwrap();
            assert_eq!(got, Dequeued::Packet(384));
        }

        #[test]
        fn next_packet_hands_back_a_buffer_with_a_bad_index_unless_it_was_the_last() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            kernel.with(|k| k.push_done(99, 10, 0));
            let err = enc.next_packet(SECOND, |_| ()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            // Not the last: the buffer goes back to the driver.
            assert_eq!(
                only(&kernel.take_log(), "QBUF"),
                [call("QBUF", CAP, 99, 10)]
            );
            // The last one is not queued again.
            kernel.with(|k| k.push_done(99, 10, BUF_FLAG_LAST));
            let err = enc.next_packet(SECOND, |_| ()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert!(only(&kernel.take_log(), "QBUF").is_empty());
        }

        #[test]
        fn next_packet_skips_data_offset_bytes_and_reports_flags_and_sequence() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let frame = frame_of(384, 11);
            kernel.with(|k| k.data_offset = 100);
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            let got = enc
                .next_packet(SECOND, |p| (p.data.to_vec(), p.keyframe, p.sequence))
                .unwrap();
            assert_eq!(got, Dequeued::Packet((frame[100..].to_vec(), true, 0)));
            enc.queue_frame(&frame, Duration::ZERO, SECOND).unwrap();
            let got = enc
                .next_packet(SECOND, |p| (p.data.len(), p.keyframe, p.sequence))
                .unwrap();
            assert_eq!(got, Dequeued::Packet((284, false, 1)));
        }

        // --- Encoder::open: setup path on the FakeKernel ---

        /// A 16x16 config with two buffers per queue and 4096-byte coded buffers.
        fn setup_cfg() -> EncoderConfig {
            EncoderConfig {
                width: 16,
                height: 16,
                output_buffers: 2,
                capture_buffers: 2,
                coded_buffer_size: 4096,
                ..Default::default()
            }
        }

        fn open_on(kernel: &FakeKernel, cfg: &EncoderConfig) -> io::Result<Encoder> {
            Encoder::from_file(kernel.file(), cfg)
        }

        /// The error's text ends with the OS error `errno` (the context wraps it).
        fn has_os(err: &io::Error, errno: i32) -> bool {
            err.to_string()
                .ends_with(&io::Error::from_raw_os_error(errno).to_string())
        }

        fn names(log: &[fake::Call]) -> Vec<&'static str> {
            log.iter().map(|c| c.name).collect()
        }

        /// The calls with this name.
        fn only(log: &[fake::Call], name: &str) -> Vec<fake::Call> {
            log.iter().filter(|c| c.name == name).copied().collect()
        }

        #[test]
        fn open_refuses_a_zero_size_before_touching_the_device() {
            let kernel = FakeKernel::install();
            for (width, height) in [(0, 16), (16, 0), (0, 0)] {
                let cfg = EncoderConfig {
                    width,
                    height,
                    ..setup_cfg()
                };
                let err = open_on(&kernel, &cfg).err().unwrap();
                assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{width}x{height}");
                assert_eq!(err.to_string(), "encoder size must be non-zero");
                assert!(kernel.take_log().is_empty(), "{width}x{height}");
            }
        }

        #[test]
        fn open_reports_a_failing_querycap_with_context() {
            let kernel = FakeKernel::install();
            kernel.with(|k| k.fail("QUERYCAP", 0, 0, libc::EIO));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::EIO), "{err}");
            assert!(err.to_string().starts_with("VIDIOC_QUERYCAP: "), "{err}");
            assert_eq!(names(&kernel.take_log()), ["QUERYCAP"]);
        }

        #[test]
        fn open_refuses_a_node_that_is_not_a_streaming_m2m_encoder() {
            let kernel = FakeKernel::install();
            // The node's own capabilities (device_caps) decide.
            let with_caps = |caps: u32, driver: u32| {
                kernel.with(|k| {
                    k.capabilities = driver | CAP_DEVICE_CAPS;
                    k.device_caps = caps;
                });
                open_on(&kernel, &setup_cfg()).err().unwrap()
            };
            let good = CAP_VIDEO_M2M_MPLANE | CAP_STREAMING;
            // Not memory-to-memory at all: a camera.
            let err = with_caps(CAP_VIDEO_CAPTURE | CAP_STREAMING, good);
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert!(err.to_string().contains("not a multi-planar"), "{err}");
            // Single-planar M2M.
            let err = with_caps(CAP_VIDEO_M2M | CAP_STREAMING, good);
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert!(err.to_string().contains("single-planar"), "{err}");
            // No streaming I/O.
            let err = with_caps(CAP_VIDEO_M2M_MPLANE, good);
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert!(err.to_string().contains("no streaming"), "{err}");
            // None of them got as far as a format.
            let log = kernel.take_log();
            assert!(log.iter().all(|c| c.name == "QUERYCAP"), "{log:?}");
            assert_eq!(log.len(), 3);
        }

        #[test]
        fn open_sets_the_coded_format_first_then_the_raw_one_with_the_asked_sizes() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                width: 32,
                height: 24,
                input: PIX_FMT_NV12,
                stride: 48,
                coded_buffer_size: 8192,
                ..setup_cfg()
            };
            let enc = open_on(&kernel, &cfg).unwrap();
            let log = kernel.take_log();
            let fmts: Vec<_> = log.iter().filter(|c| c.name == "S_FMT").collect();
            assert_eq!(
                fmts.iter().map(|c| (c.typ, c.id)).collect::<Vec<_>>(),
                [(CAP, PIX_FMT_H264.code()), (OUT, PIX_FMT_NV12.code())]
            );
            assert!(
                !log.iter().any(|c| c.name == "S_PARM" || c.name == "S_CTRL"),
                "no frame rate or control without a config for it: {log:?}"
            );

            let out = enc.output_format();
            assert_eq!((out.width, out.height), (32, 24));
            assert_eq!(out.pixelformat, PIX_FMT_NV12.code());
            assert_eq!(out.field, FIELD_NONE);
            assert_eq!(out.plane_fmt[0].bytesperline, 48);
            assert_eq!(out.plane_fmt[0].sizeimage, 48 * 24 * 3 / 2);
            let cap = enc.capture_format();
            assert_eq!((cap.width, cap.height), (32, 24));
            assert_eq!(cap.pixelformat, PIX_FMT_H264.code());
            assert_eq!(cap.field, FIELD_NONE);
            assert_eq!(cap.plane_fmt[0].sizeimage, 8192);
            // The coded buffers have the size the driver kept.
            assert!(enc.cap_maps.iter().all(|m| m.len == 8192));
            assert!(enc.out_maps.iter().all(|m| m.len == 48 * 24 * 3 / 2));
        }

        #[test]
        fn open_leaves_the_stride_and_coded_size_to_the_driver_when_zero() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                stride: 0,
                coded_buffer_size: 0,
                ..setup_cfg()
            };
            let enc = open_on(&kernel, &cfg).unwrap();
            assert_eq!(enc.output_format().plane_fmt[0].bytesperline, 16);
            assert_eq!(
                enc.capture_format().plane_fmt[0].sizeimage,
                fake::DEFAULT_CODED_SIZE
            );
        }

        #[test]
        fn open_reports_a_failing_s_fmt_on_either_queue_with_its_context() {
            let kernel = FakeKernel::install();
            kernel.with(|k| k.fail("S_FMT", CAP, 0, libc::EINVAL));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::EINVAL), "{err}");
            assert!(
                err.to_string()
                    .starts_with("VIDIOC_S_FMT (CAPTURE, H264): "),
                "{err}"
            );
            // The raw format was never tried, and nothing was requested.
            assert_eq!(names(&kernel.take_log()), ["QUERYCAP", "S_FMT"]);

            kernel.with(|k| {
                k.clear_failures();
                k.fail("S_FMT", OUT, 0, libc::EBUSY)
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::EBUSY), "{err}");
            assert!(
                err.to_string().starts_with("VIDIOC_S_FMT (OUTPUT): "),
                "{err}"
            );
            assert_eq!(names(&kernel.take_log()), ["QUERYCAP", "S_FMT", "S_FMT"]);
        }

        #[test]
        fn open_refuses_a_driver_that_changes_the_pixel_format() {
            let kernel = FakeKernel::install();
            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == CAP {
                        p.pixelformat = PIX_FMT_YUV420.code();
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(
                err.to_string(),
                "encoder does not produce H264 (driver chose YU12)"
            );
            // It stopped before the raw format.
            assert_eq!(only(&kernel.take_log(), "S_FMT").len(), 1);

            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == OUT {
                        p.pixelformat = PIX_FMT_H264.code();
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(
                err.to_string(),
                "encoder does not take YU12 input (driver chose H264)"
            );
            // Nothing was requested.
            assert!(only(&kernel.take_log(), "REQBUFS").is_empty());
        }

        #[test]
        fn open_refuses_a_driver_that_adjusts_the_size() {
            let kernel = FakeKernel::install();
            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == OUT {
                        p.width += 16;
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(err.to_string(), "encoder adjusted 16x16 to 32x16");

            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == OUT {
                        p.height += 16;
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(err.to_string(), "encoder adjusted 16x16 to 16x32");
            assert!(only(&kernel.take_log(), "REQBUFS").is_empty());
        }

        #[test]
        fn open_refuses_a_multi_plane_format_on_either_queue() {
            let kernel = FakeKernel::install();
            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == OUT {
                        p.num_planes = 2;
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert!(
                err.to_string().starts_with("OUTPUT format uses 2 planes"),
                "{err}"
            );

            kernel.with(|k| {
                k.tweak_format = Some(|typ, p| {
                    if typ == CAP {
                        p.num_planes = 3;
                    }
                })
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert!(
                err.to_string().starts_with("CAPTURE format uses 3 planes"),
                "{err}"
            );
            assert!(only(&kernel.take_log(), "REQBUFS").is_empty());
        }

        #[test]
        fn open_sets_the_frame_rate_on_the_output_queue_only_when_asked() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                fps: Some(Fract {
                    numerator: 25,
                    denominator: 2,
                }),
                ..setup_cfg()
            };
            drop(open_on(&kernel, &cfg).unwrap());
            // timeperframe is the inverse of the frame rate.
            assert_eq!(
                only(&kernel.take_log(), "S_PARM"),
                [call("S_PARM", OUT, 2, 25)]
            );

            kernel.with(|k| k.fail("S_PARM", OUT, 0, libc::ENOTTY));
            let err = open_on(&kernel, &cfg).err().unwrap();
            assert!(has_os(&err, libc::ENOTTY), "{err}");
            assert!(
                err.to_string().starts_with("VIDIOC_S_PARM (OUTPUT): "),
                "{err}"
            );
            let log = kernel.take_log();
            assert!(!names(&log).contains(&"REQBUFS"), "{log:?}");

            // A zero fraction is refused before any ioctl.
            for (numerator, denominator) in [(0, 1), (1, 0)] {
                let cfg = EncoderConfig {
                    fps: Some(Fract {
                        numerator,
                        denominator,
                    }),
                    ..setup_cfg()
                };
                let err = open_on(&kernel, &cfg).err().unwrap();
                assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
                assert!(only(&kernel.take_log(), "S_PARM").is_empty());
            }
        }

        #[test]
        fn open_sets_every_asked_control_in_order_with_its_value() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                bitrate_mode: Some(1),
                bitrate: Some(i32::MAX as u32),
                profile: Some(4),
                level: Some(11),
                i_period: Some(30),
                repeat_seq_header: Some(true),
                ..setup_cfg()
            };
            drop(open_on(&kernel, &cfg).unwrap());
            assert_eq!(
                only(&kernel.take_log(), "S_CTRL"),
                [
                    call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE_MODE, 1),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE, i32::MAX.into()),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_H264_PROFILE, 4),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_H264_LEVEL, 11),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_H264_I_PERIOD, 30),
                    call("S_CTRL", 0, CID_MPEG_VIDEO_REPEAT_SEQ_HEADER, 1),
                ]
            );

            // Each control alone, and the header flag both ways.
            let one = |cfg: EncoderConfig| {
                drop(open_on(&kernel, &cfg).unwrap());
                only(&kernel.take_log(), "S_CTRL")
            };
            let base = setup_cfg;
            assert_eq!(
                one(EncoderConfig {
                    bitrate_mode: Some(0),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE_MODE, 0)]
            );
            assert_eq!(
                one(EncoderConfig {
                    bitrate: Some(0),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_BITRATE, 0)]
            );
            assert_eq!(
                one(EncoderConfig {
                    profile: Some(8),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_H264_PROFILE, 8)]
            );
            assert_eq!(
                one(EncoderConfig {
                    level: Some(13),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_H264_LEVEL, 13)]
            );
            assert_eq!(
                one(EncoderConfig {
                    i_period: Some(0),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_H264_I_PERIOD, 0)]
            );
            assert_eq!(
                one(EncoderConfig {
                    repeat_seq_header: Some(false),
                    ..base()
                }),
                [call("S_CTRL", 0, CID_MPEG_VIDEO_REPEAT_SEQ_HEADER, 0)]
            );
            assert!(one(base()).is_empty());
        }

        #[test]
        fn open_names_the_control_whose_ioctl_failed_and_stops() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                bitrate_mode: Some(1),
                bitrate: Some(1000),
                profile: Some(4),
                level: Some(11),
                i_period: Some(30),
                repeat_seq_header: Some(true),
                ..setup_cfg()
            };
            for (nth, what) in [
                (0, "VIDIOC_S_CTRL bitrate mode = 1: "),
                (1, "VIDIOC_S_CTRL bitrate = 1000: "),
                (2, "VIDIOC_S_CTRL H264 profile = 4: "),
                (3, "VIDIOC_S_CTRL H264 level = 11: "),
                (4, "VIDIOC_S_CTRL H264 I-period = 30: "),
                (5, "VIDIOC_S_CTRL repeat sequence header = 1: "),
            ] {
                kernel.take_log();
                kernel.with(|k| {
                    k.clear_failures();
                    k.fail("S_CTRL", 0, nth, libc::ERANGE)
                });
                let err = open_on(&kernel, &cfg).err().unwrap();
                assert!(has_os(&err, libc::ERANGE), "{err}");
                assert!(err.to_string().starts_with(what), "{err}");
                let log = kernel.take_log();
                assert_eq!(only(&log, "S_CTRL").len(), nth + 1, "{what}");
                assert!(!names(&log).contains(&"REQBUFS"), "{what}");
            }
        }

        #[test]
        fn open_refuses_a_bitrate_or_i_period_that_does_not_fit_a_control() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                bitrate: Some(i32::MAX as u32 + 1),
                ..setup_cfg()
            };
            let err = open_on(&kernel, &cfg).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(err.to_string(), "bitrate 2147483648 too large");
            let cfg = EncoderConfig {
                i_period: Some(u32::MAX),
                ..setup_cfg()
            };
            let err = open_on(&kernel, &cfg).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(err.to_string(), "I-period 4294967295 too large");
            let log = kernel.take_log();
            assert!(!names(&log).contains(&"S_CTRL"), "{log:?}");
            assert!(!names(&log).contains(&"REQBUFS"), "{log:?}");
        }

        #[test]
        fn open_requests_at_least_one_buffer_per_queue_and_maps_what_it_is_granted() {
            let kernel = FakeKernel::install();
            // Zero asked for means one.
            let cfg = EncoderConfig {
                output_buffers: 0,
                capture_buffers: 0,
                ..setup_cfg()
            };
            let enc = open_on(&kernel, &cfg).unwrap();
            let log = kernel.take_log();
            assert_eq!(
                only(&log, "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_MMAP, 1),
                    call("REQBUFS", CAP, MEMORY_MMAP, 1)
                ]
            );
            assert_eq!(enc.output_buffer_count(), 1);
            drop(enc);
            kernel.take_log();

            // The driver grants fewer than asked: only those are mapped and queued.
            kernel.with(|k| k.max_buffers = 1);
            let cfg = EncoderConfig {
                output_buffers: 3,
                capture_buffers: 5,
                ..setup_cfg()
            };
            let enc = open_on(&kernel, &cfg).unwrap();
            let log = kernel.take_log();
            assert_eq!(
                only(&log, "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_MMAP, 3),
                    call("REQBUFS", CAP, MEMORY_MMAP, 5)
                ]
            );
            assert_eq!(only(&log, "QUERYBUF").len(), 2);
            assert_eq!(only(&log, "QBUF"), [call("QBUF", CAP, 0, 0)]);
            assert_eq!(enc.output_buffer_count(), 1);
            assert_eq!((enc.out_maps.len(), enc.cap_maps.len()), (1, 1));
            assert_eq!(enc.out_free, [0]);
            assert_eq!(enc.free_output_buffers(), 1);
        }

        #[test]
        fn open_lists_the_free_output_buffers_so_that_buffer_zero_is_taken_first() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                output_buffers: 3,
                ..setup_cfg()
            };
            let mut enc = open_on(&kernel, &cfg).unwrap();
            assert_eq!(enc.out_free, [2, 1, 0]);
            assert_eq!(enc.out_count, 3);
            kernel.take_log();
            enc.queue_frame(&[1; 384], Duration::ZERO, SECOND).unwrap();
            assert_eq!(
                only(&kernel.take_log(), "QBUF"),
                [call("QBUF", OUT, 0, 384)]
            );
        }

        #[test]
        fn open_maps_each_buffer_at_its_own_offset() {
            let kernel = FakeKernel::install();
            let mut enc = small_encoder(&kernel);
            let first: Vec<u8> = (0..384u32).map(|i| (i * 3 + 1) as u8).collect();
            let second: Vec<u8> = (0..384u32).map(|i| (i * 5 + 2) as u8).collect();
            enc.queue_frame(&first, Duration::from_millis(1), SECOND)
                .unwrap();
            enc.queue_frame(&second, Duration::from_millis(2), SECOND)
                .unwrap();
            for want in [&first, &second] {
                let got = enc.next_packet(SECOND, |p| p.data.to_vec()).unwrap();
                assert_eq!(got, Dequeued::Packet(want.clone()));
            }
            // Distinct, page-separated ranges, all mapped.
            for maps in [&enc.out_maps, &enc.cap_maps] {
                assert_eq!(maps.len(), 2);
                assert_ne!(maps[0].ptr, maps[1].ptr);
                assert!(maps.iter().all(|m| !m.ptr.is_null()));
            }
        }

        #[test]
        fn open_takes_dmabuf_output_without_mapping_it() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                output_memory: OutputMemory::Dmabuf,
                ..setup_cfg()
            };
            let enc = open_on(&kernel, &cfg).unwrap();
            let log = kernel.take_log();
            assert_eq!(
                only(&log, "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_DMABUF, 2),
                    call("REQBUFS", CAP, MEMORY_MMAP, 2)
                ]
            );
            // Only the CAPTURE buffers are queried and mapped.
            assert!(
                only(&log, "QUERYBUF").iter().all(|c| c.typ == CAP),
                "{log:?}"
            );
            assert!(enc.out_maps.is_empty());
            assert_eq!(enc.cap_maps.len(), 2);
            assert_eq!(enc.out_count, 2);
            assert_eq!(enc.out_free, [1, 0]);
            drop(enc);
            // The release names the memory the buffers were requested with.
            assert_eq!(
                only(&kernel.take_log(), "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_DMABUF, 0),
                    call("REQBUFS", CAP, MEMORY_MMAP, 0)
                ]
            );
        }

        #[test]
        fn open_reports_a_failing_reqbufs_and_releases_what_was_requested() {
            let kernel = FakeKernel::install();
            kernel.with(|k| k.fail("REQBUFS", OUT, 0, libc::ENOMEM));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::ENOMEM), "{err}");
            assert!(
                err.to_string().starts_with("VIDIOC_REQBUFS (OUTPUT): "),
                "{err}"
            );
            // Only the OUTPUT queue had been requested, so only it is released.
            assert_eq!(
                only(&kernel.take_log(), "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_MMAP, 2),
                    call("REQBUFS", OUT, MEMORY_MMAP, 0)
                ]
            );
            kernel.with(|k| k.clear_failures());

            kernel.with(|k| k.fail("REQBUFS", CAP, 0, libc::ENOMEM));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::ENOMEM), "{err}");
            assert!(
                err.to_string().starts_with("VIDIOC_REQBUFS (CAPTURE): "),
                "{err}"
            );
            assert_eq!(
                only(&kernel.take_log(), "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_MMAP, 2),
                    call("REQBUFS", CAP, MEMORY_MMAP, 2),
                    call("REQBUFS", OUT, MEMORY_MMAP, 0),
                    call("REQBUFS", CAP, MEMORY_MMAP, 0)
                ]
            );
        }

        #[test]
        fn open_refuses_a_driver_that_grants_no_buffers() {
            let kernel = FakeKernel::install();
            kernel.with(|k| k.max_buffers = 0);
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Other);
            assert_eq!(err.to_string(), "driver granted no OUTPUT buffers");
            assert_eq!(
                only(&kernel.take_log(), "REQBUFS"),
                [
                    call("REQBUFS", OUT, MEMORY_MMAP, 2),
                    call("REQBUFS", OUT, MEMORY_MMAP, 0)
                ]
            );

            kernel.with(|k| {
                k.max_buffers = 32;
                k.max_capture_buffers = Some(0);
            });
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::Other);
            assert_eq!(err.to_string(), "driver granted no CAPTURE buffers");
            // Both were requested, so both are released.
            assert_eq!(only(&kernel.take_log(), "REQBUFS").len(), 4);
        }

        #[test]
        fn open_names_the_buffer_mapping_that_failed() {
            let kernel = FakeKernel::install();
            for (typ, nth, what) in [
                (OUT, 0, "mapping an OUTPUT buffer: "),
                (OUT, 1, "mapping an OUTPUT buffer: "),
                (CAP, 0, "mapping a CAPTURE buffer: "),
                (CAP, 1, "mapping a CAPTURE buffer: "),
            ] {
                kernel.take_log();
                kernel.with(|k| {
                    k.clear_failures();
                    k.fail("QUERYBUF", typ, nth, libc::EIO)
                });
                let err = open_on(&kernel, &setup_cfg()).err().unwrap();
                assert!(has_os(&err, libc::EIO), "{err}");
                assert!(err.to_string().starts_with(what), "{err}");
                let log = kernel.take_log();
                // It stops at the failing buffer, and what was requested is released.
                let queried = only(&log, "QUERYBUF");
                assert_eq!(
                    queried.iter().filter(|c| c.typ == typ).count(),
                    nth + 1,
                    "{typ} {nth}"
                );
                assert_eq!(
                    only(&log, "REQBUFS")
                        .iter()
                        .filter(|c| c.value == 0)
                        .count(),
                    if typ == OUT { 1 } else { 2 }
                );
            }
        }

        #[test]
        fn open_queues_every_capture_buffer_before_streaming_and_reports_a_failing_qbuf() {
            let kernel = FakeKernel::install();
            let cfg = EncoderConfig {
                capture_buffers: 3,
                ..setup_cfg()
            };
            drop(open_on(&kernel, &cfg).unwrap());
            let log = kernel.take_log();
            assert_eq!(
                only(&log, "QBUF"),
                [
                    call("QBUF", CAP, 0, 0),
                    call("QBUF", CAP, 1, 0),
                    call("QBUF", CAP, 2, 0)
                ]
            );
            let pos = |name: &str| log.iter().position(|c| c.name == name).unwrap();
            assert!(log.iter().rposition(|c| c.name == "QBUF").unwrap() < pos("STREAMON"));

            kernel.with(|k| k.fail("QBUF", CAP, 1, libc::EIO));
            let err = open_on(&kernel, &cfg).err().unwrap();
            assert!(has_os(&err, libc::EIO), "{err}");
            assert!(
                err.to_string().starts_with("VIDIOC_QBUF (CAPTURE): "),
                "{err}"
            );
            let log = kernel.take_log();
            assert_eq!(only(&log, "QBUF").len(), 2);
            assert!(!names(&log).contains(&"STREAMON"));
        }

        #[test]
        fn open_starts_capture_then_output_and_stops_only_what_started() {
            let kernel = FakeKernel::install();
            let enc = open_on(&kernel, &setup_cfg()).unwrap();
            let log = kernel.take_log();
            assert_eq!(
                only(&log, "STREAMON"),
                [call("STREAMON", CAP, 0, 0), call("STREAMON", OUT, 0, 0)]
            );
            assert_eq!(kernel.with(|k| k.streaming()), (true, true));
            drop(enc);
            assert_eq!(
                names(&kernel.take_log()),
                ["STREAMOFF", "STREAMOFF", "REQBUFS", "REQBUFS"]
            );

            // CAPTURE refused: nothing started, so nothing is stopped.
            kernel.with(|k| k.fail("STREAMON", CAP, 0, libc::EIO));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::EIO), "{err}");
            assert!(err.to_string().starts_with("VIDIOC_STREAMON: "), "{err}");
            let log = kernel.take_log();
            assert!(!names(&log).contains(&"STREAMOFF"), "{log:?}");
            assert_eq!(only(&log, "STREAMON").len(), 1);
            assert_eq!(only(&log, "REQBUFS").len(), 4);
            kernel.with(|k| k.clear_failures());

            // OUTPUT refused: CAPTURE was started and is stopped again.
            kernel.with(|k| k.fail("STREAMON", OUT, 0, libc::EIO));
            let err = open_on(&kernel, &setup_cfg()).err().unwrap();
            assert!(has_os(&err, libc::EIO), "{err}");
            assert!(err.to_string().starts_with("VIDIOC_STREAMON: "), "{err}");
            let log = kernel.take_log();
            assert_eq!(only(&log, "STREAMOFF"), [call("STREAMOFF", CAP, 0, 0)]);
            assert_eq!(kernel.with(|k| k.streaming()), (false, false));
        }

        #[test]
        fn open_by_path_opens_the_node_read_write_and_reports_a_missing_one() {
            let kernel = FakeKernel::install();
            let enc = Encoder::open(&kernel.path(), &setup_cfg()).unwrap();
            assert!(kernel.with(|k| k.nonblocking));
            drop(enc);
            let err = Encoder::open("/nonexistent/tailvision-video", &setup_cfg())
                .err()
                .unwrap();
            assert_eq!(err.kind(), io::ErrorKind::NotFound);
        }
    }

    /// A scripted stand-in for the kernel side of a V4L2 M2M encoder node, so
    /// the host tests can drive [`Encoder`] through its real code: `xioctl`
    /// and [`wait`] ask it first (in test builds only) and it answers for its
    /// own file, a memfd. The buffers QUERYBUF reports are ranges of that
    /// memfd, so the encoder's own `mmap` calls run unchanged and map them.
    ///
    /// The fake is per thread (each test has its own). It models a small
    /// "encoder": a frame queued on OUTPUT is copied into the next queued
    /// CAPTURE buffer as its packet, with the frame's timestamp;
    /// ENCODER_CMD STOP ends the stream with an empty LAST buffer. Every call
    /// is logged, and [`State`] holds the knobs for scripted answers.
    #[cfg(test)]
    pub(super) mod fake {
        use super::*;
        use std::cell::RefCell;
        use std::collections::{HashMap, VecDeque};
        use std::os::unix::fs::{FileExt, MetadataExt};
        use std::os::unix::io::FromRawFd;

        thread_local! {
            static KERNEL: RefCell<Option<State>> = const { RefCell::new(None) };
        }

        /// Size of a coded buffer when S_FMT asks for 0 ("driver chooses").
        pub const DEFAULT_CODED_SIZE: u32 = 65536;

        /// One intercepted call, in the order the code under test made it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Call {
            /// The request without its prefix ("S_FMT", "QBUF", ...), or "poll".
            pub name: &'static str,
            /// The queue (buffer type) the call names; 0 when it names none.
            pub typ: u32,
            /// S_FMT: pixel format. REQBUFS: memory. QUERYBUF/QBUF: buffer
            /// index. S_PARM: timeperframe numerator. G_CTRL/S_CTRL: control
            /// id. ENCODER_CMD: command. poll: requested events. Else 0.
            pub id: u32,
            /// REQBUFS: count. QBUF: bytesused. S_PARM: timeperframe
            /// denominator. S_CTRL: value. poll: timeout in ms. Else 0.
            pub value: i64,
        }

        pub fn call(name: &'static str, typ: u32, id: u32, value: i64) -> Call {
            Call {
                name,
                typ,
                id,
                value,
            }
        }

        #[derive(Default)]
        struct Queue {
            fmt: PixFormatMplane,
            /// (mmap offset, length) of each buffer; (0, 0) for DMABUF.
            bufs: Vec<(u32, u32)>,
            /// Buffers the driver holds (CAPTURE: waiting for a packet).
            queued: VecDeque<u32>,
            streaming: bool,
        }

        /// A raw frame waiting on the OUTPUT queue.
        struct Frame {
            index: u32,
            data: Vec<u8>,
            timestamp: [libc::c_long; 2],
        }

        /// A filled CAPTURE buffer waiting for DQBUF.
        struct Done {
            index: u32,
            bytesused: u32,
            flags: u32,
            timestamp: [libc::c_long; 2],
            sequence: u32,
        }

        pub struct State {
            memfd: File,
            dev: u64,
            ino: u64,
            next_offset: u32,
            /// Every intercepted ioctl and poll so far; tests may clear it.
            pub log: Vec<Call>,
            /// QUERYCAP's `capabilities` and `device_caps`.
            pub capabilities: u32,
            pub device_caps: u32,
            /// REQBUFS grants at most this many buffers.
            pub max_buffers: u32,
            /// When set, REQBUFS grants CAPTURE at most this many instead.
            pub max_capture_buffers: Option<u32>,
            /// Called on the format S_FMT is about to return (queue type,
            /// format), to play a driver that adjusts what was asked for.
            pub tweak_format: Option<fn(u32, &mut PixFormatMplane)>,
            /// Scripted poll results, used before the modelled readiness:
            /// `Ok(revents)` (0 is a timeout) or `Err(errno)`.
            pub polls: VecDeque<Result<i16, i32>>,
            /// False stalls the encoder: frames stay queued, no packets appear.
            pub encode: bool,
            /// The `data_offset` DQBUF reports for CAPTURE packets.
            pub data_offset: u32,
            /// O_NONBLOCK was set on the fd of the last intercepted ioctl.
            pub nonblocking: bool,
            failures: Vec<(&'static str, u32, usize, i32)>,
            ctrls: HashMap<u32, i32>,
            output: Queue,
            capture: Queue,
            frames: VecDeque<Frame>,
            done_output: VecDeque<u32>,
            done_capture: VecDeque<Done>,
            sequence: u32,
            stopping: bool,
            last_sent: bool,
        }

        fn page_size() -> u32 {
            // SAFETY: sysconf has no preconditions.
            unsafe { libc::sysconf(libc::_SC_PAGESIZE) as u32 }
        }

        fn set_errno(errno: i32) {
            // SAFETY: __errno_location returns this thread's errno.
            unsafe { *libc::__errno_location() = errno };
        }

        impl State {
            fn new() -> Self {
                // SAFETY: the name is a valid C string.
                let fd = unsafe { libc::memfd_create(c"fake-m2m".as_ptr(), libc::MFD_CLOEXEC) };
                assert!(fd >= 0, "memfd_create: {}", io::Error::last_os_error());
                // SAFETY: fd is a fresh descriptor that nothing else owns.
                let memfd = unsafe { File::from_raw_fd(fd) };
                let meta = memfd.metadata().unwrap();
                let caps = CAP_VIDEO_M2M_MPLANE | CAP_STREAMING;
                State {
                    dev: meta.dev(),
                    ino: meta.ino(),
                    memfd,
                    next_offset: 0,
                    log: Vec::new(),
                    capabilities: caps | CAP_DEVICE_CAPS,
                    device_caps: caps,
                    max_buffers: 32,
                    max_capture_buffers: None,
                    tweak_format: None,
                    polls: VecDeque::new(),
                    encode: true,
                    data_offset: 0,
                    nonblocking: false,
                    failures: Vec::new(),
                    ctrls: HashMap::new(),
                    output: Queue::default(),
                    capture: Queue::default(),
                    frames: VecDeque::new(),
                    done_output: VecDeque::new(),
                    done_capture: VecDeque::new(),
                    sequence: 0,
                    stopping: false,
                    last_sent: false,
                }
            }

            /// Makes the `nth` (0-based) call of `name` on queue `typ` (0: any
            /// queue) fail with `errno`. Calls are counted over [`State::log`].
            pub fn fail(&mut self, name: &'static str, typ: u32, nth: usize, errno: i32) {
                self.failures.push((name, typ, nth, errno));
            }

            /// Forgets the scripted failures.
            pub fn clear_failures(&mut self) {
                self.failures.clear();
            }

            /// Makes CAPTURE buffer `index` (maybe one that does not exist)
            /// ready for DQBUF with `bytesused` bytes and these `flags`.
            pub fn push_done(&mut self, index: u32, bytesused: u32, flags: u32) {
                self.done_capture.push_back(Done {
                    index,
                    bytesused,
                    flags,
                    timestamp: [0; 2],
                    sequence: 0,
                });
            }

            /// Un-stalls the encoder: the frames held back are encoded now.
            pub fn resume(&mut self) {
                self.encode = true;
                self.run();
            }

            pub fn streaming(&self) -> (bool, bool) {
                (self.output.streaming, self.capture.streaming)
            }

            /// (mmap offset, length) of every buffer of queue `typ`.
            pub fn buffers(&mut self, typ: u32) -> Vec<(u32, u32)> {
                self.queue(typ).unwrap().bufs.clone()
            }

            /// True when `fd` is an open description of this fake's memfd,
            /// however it was opened (a dup, or through /proc/self/fd).
            fn owns(&self, fd: RawFd) -> bool {
                // SAFETY: all-zero is a valid stat; fstat fills it or fails.
                let mut st: libc::stat = unsafe { zeroed() };
                // SAFETY: st is a valid stat buffer.
                let r = unsafe { libc::fstat(fd, &mut st) };
                r == 0 && st.st_dev as u64 == self.dev && st.st_ino as u64 == self.ino
            }

            /// Logs `c`; the scripted errno if this very call is to fail.
            fn enter(&mut self, c: Call) -> Result<(), i32> {
                self.log.push(c);
                let same = |name: &str, typ: u32| name == c.name && (typ == 0 || typ == c.typ);
                for &(name, typ, nth, errno) in &self.failures {
                    if !same(name, typ) {
                        continue;
                    }
                    let seen = self
                        .log
                        .iter()
                        .filter(|l| l.name == name && (typ == 0 || typ == l.typ));
                    if seen.count() == nth + 1 {
                        return Err(errno);
                    }
                }
                Ok(())
            }

            fn queue(&mut self, typ: u32) -> Result<&mut Queue, i32> {
                match typ {
                    BUF_TYPE_VIDEO_OUTPUT_MPLANE => Ok(&mut self.output),
                    BUF_TYPE_VIDEO_CAPTURE_MPLANE => Ok(&mut self.capture),
                    _ => Err(libc::EINVAL),
                }
            }

            /// The plane of a single-plane MPLANE buffer argument.
            ///
            /// # Safety
            /// `buf.m.userptr` must be null or point at a live `Plane`.
            unsafe fn plane<'a>(buf: &Buffer) -> Result<&'a mut Plane, i32> {
                // SAFETY: every member of the union is plain integers.
                let p = unsafe { buf.m.userptr } as *mut Plane;
                if p.is_null() || buf.length < 1 {
                    return Err(libc::EINVAL);
                }
                // SAFETY: the caller keeps the plane alive across the ioctl.
                Ok(unsafe { &mut *p })
            }

            /// Answers one ioctl on the fake's file.
            ///
            /// # Safety
            /// `arg` must point at the struct `req` is issued with (xioctl
            /// checks its size against the request number).
            unsafe fn ioctl(&mut self, req: u32, arg: *mut u8) -> Result<(), i32> {
                match req {
                    VIDIOC_QUERYCAP => {
                        // SAFETY: QUERYCAP's argument is a Capability.
                        let cap = unsafe { &mut *(arg as *mut Capability) };
                        self.enter(call("QUERYCAP", 0, 0, 0))?;
                        cap.driver[..8].copy_from_slice(b"fake-m2m");
                        cap.card[..10].copy_from_slice(b"FakeKernel");
                        cap.capabilities = self.capabilities;
                        cap.device_caps = self.device_caps;
                    }
                    VIDIOC_S_FMT_MPLANE | VIDIOC_G_FMT => {
                        // SAFETY: both take a v4l2_format.
                        let f = unsafe { &mut *(arg as *mut MplaneFormat) };
                        let typ = f.typ;
                        if req == VIDIOC_G_FMT {
                            self.enter(call("G_FMT", typ, 0, 0))?;
                            f.fmt.pix_mp = self.queue(typ)?.fmt;
                            return Ok(());
                        }
                        // SAFETY: every member of the union is plain integers.
                        let mut pix = unsafe { f.fmt.pix_mp };
                        self.enter(call("S_FMT", typ, pix.pixelformat, 0))?;
                        self.queue(typ)?;
                        // Only single-plane formats exist here; a request for
                        // any other plane count is refused, as a driver would.
                        if pix.num_planes != 1 {
                            return Err(libc::EINVAL);
                        }
                        let p = &mut pix.plane_fmt[0];
                        if typ == BUF_TYPE_VIDEO_CAPTURE_MPLANE {
                            if p.sizeimage == 0 {
                                p.sizeimage = DEFAULT_CODED_SIZE;
                            }
                            p.bytesperline = 0;
                        } else {
                            if p.bytesperline == 0 {
                                p.bytesperline = pix.width;
                            }
                            p.sizeimage = p.bytesperline * pix.height * 3 / 2;
                        }
                        if let Some(tweak) = self.tweak_format {
                            tweak(typ, &mut pix);
                        }
                        self.queue(typ)?.fmt = pix;
                        f.fmt.pix_mp = pix;
                    }
                    VIDIOC_S_PARM => {
                        // SAFETY: S_PARM's argument is a v4l2_streamparm.
                        let p = unsafe { &mut *(arg as *mut StreamParm) };
                        // SAFETY: every member of the union is plain integers.
                        let tpf = unsafe { p.parm.fields.timeperframe };
                        self.enter(call("S_PARM", p.typ, tpf.numerator, tpf.denominator.into()))?;
                        self.queue(p.typ)?;
                    }
                    VIDIOC_G_CTRL | VIDIOC_S_CTRL => {
                        // SAFETY: both take a v4l2_control.
                        let c = unsafe { &mut *(arg as *mut Control) };
                        if req == VIDIOC_S_CTRL {
                            self.enter(call("S_CTRL", 0, c.id, c.value.into()))?;
                            self.ctrls.insert(c.id, c.value);
                        } else {
                            self.enter(call("G_CTRL", 0, c.id, 0))?;
                            c.value = *self.ctrls.get(&c.id).ok_or(libc::EINVAL)?;
                        }
                    }
                    VIDIOC_REQBUFS => {
                        // SAFETY: REQBUFS's argument is a v4l2_requestbuffers.
                        let r = unsafe { &mut *(arg as *mut RequestBuffers) };
                        self.enter(call("REQBUFS", r.typ, r.memory, r.count.into()))?;
                        let most = match (r.typ, self.max_capture_buffers) {
                            (BUF_TYPE_VIDEO_CAPTURE_MPLANE, Some(m)) => m,
                            _ => self.max_buffers,
                        };
                        let n = r.count.min(most);
                        let len = self.queue(r.typ)?.fmt.plane_fmt[0].sizeimage;
                        let mut bufs = Vec::new();
                        for _ in 0..n {
                            if r.memory == MEMORY_MMAP {
                                bufs.push((self.next_offset, len));
                                self.next_offset += len.next_multiple_of(page_size());
                            } else {
                                bufs.push((0, 0));
                            }
                        }
                        self.memfd.set_len(self.next_offset.into()).unwrap();
                        let q = self.queue(r.typ)?;
                        q.bufs = bufs;
                        q.queued.clear();
                        r.count = n;
                    }
                    VIDIOC_QUERYBUF => {
                        // SAFETY: QUERYBUF's argument is a v4l2_buffer.
                        let buf = unsafe { &mut *(arg as *mut Buffer) };
                        self.enter(call("QUERYBUF", buf.typ, buf.index, 0))?;
                        let q = self.queue(buf.typ)?;
                        let &(offset, len) = q.bufs.get(buf.index as usize).ok_or(libc::EINVAL)?;
                        // SAFETY: the caller points m.planes at its plane.
                        let plane = unsafe { Self::plane(buf)? };
                        plane.length = len;
                        plane.m.mem_offset = offset;
                    }
                    VIDIOC_QBUF => {
                        // SAFETY: QBUF's argument is a v4l2_buffer.
                        let buf = unsafe { &mut *(arg as *mut Buffer) };
                        // SAFETY: the caller points m.planes at its plane.
                        let plane = unsafe { Self::plane(buf)? };
                        let (typ, index) = (buf.typ, buf.index);
                        self.enter(call("QBUF", typ, index, plane.bytesused.into()))?;
                        let q = self.queue(typ)?;
                        let &(offset, len) = q.bufs.get(index as usize).ok_or(libc::EINVAL)?;
                        if q.queued.contains(&index) {
                            return Err(libc::EINVAL);
                        }
                        q.queued.push_back(index);
                        if typ == BUF_TYPE_VIDEO_OUTPUT_MPLANE {
                            let mut data = vec![0u8; plane.bytesused as usize];
                            if buf.memory == MEMORY_MMAP {
                                if plane.bytesused > len {
                                    return Err(libc::EINVAL);
                                }
                                self.memfd.read_exact_at(&mut data, offset.into()).unwrap();
                            } else {
                                // SAFETY: a DMABUF plane carries the caller's fd,
                                // which stays open across the ioctl.
                                let r = unsafe {
                                    libc::pread(plane.m.fd, data.as_mut_ptr().cast(), data.len(), 0)
                                };
                                data.truncate(usize::try_from(r).unwrap_or(0));
                            }
                            self.frames.push_back(Frame {
                                index,
                                data,
                                timestamp: buf.timestamp,
                            });
                        }
                        self.run();
                    }
                    VIDIOC_DQBUF => {
                        // SAFETY: DQBUF's argument is a v4l2_buffer.
                        let buf = unsafe { &mut *(arg as *mut Buffer) };
                        self.enter(call("DQBUF", buf.typ, 0, 0))?;
                        self.queue(buf.typ)?;
                        // SAFETY: the caller points m.planes at its plane.
                        let plane = unsafe { Self::plane(buf)? };
                        if buf.typ == BUF_TYPE_VIDEO_OUTPUT_MPLANE {
                            buf.index = self.done_output.pop_front().ok_or(libc::EAGAIN)?;
                        } else {
                            let ended = self.last_sent && self.done_capture.is_empty();
                            let d = self.done_capture.pop_front().ok_or(if ended {
                                libc::EPIPE
                            } else {
                                libc::EAGAIN
                            })?;
                            buf.index = d.index;
                            buf.flags = d.flags;
                            buf.timestamp = d.timestamp;
                            buf.sequence = d.sequence;
                            plane.bytesused = d.bytesused;
                            plane.data_offset = self.data_offset;
                        }
                    }
                    VIDIOC_STREAMON | VIDIOC_STREAMOFF => {
                        // SAFETY: both take a pointer to the buffer type.
                        let typ = unsafe { *(arg as *mut i32) } as u32;
                        let on = req == VIDIOC_STREAMON;
                        self.enter(call(if on { "STREAMON" } else { "STREAMOFF" }, typ, 0, 0))?;
                        let q = self.queue(typ)?;
                        q.streaming = on;
                        if !on {
                            q.queued.clear();
                            if typ == BUF_TYPE_VIDEO_OUTPUT_MPLANE {
                                self.frames.clear();
                                self.done_output.clear();
                            } else {
                                self.done_capture.clear();
                            }
                        }
                        self.run();
                    }
                    VIDIOC_ENCODER_CMD => {
                        // SAFETY: ENCODER_CMD's argument is a v4l2_encoder_cmd.
                        let c = unsafe { &mut *(arg as *mut EncoderCmd) };
                        self.enter(call("ENCODER_CMD", 0, c.cmd, 0))?;
                        self.stopping = c.cmd == ENC_CMD_STOP;
                        self.last_sent &= self.stopping;
                        self.run();
                    }
                    _ => {
                        self.enter(call("unknown", 0, req, 0))?;
                        return Err(libc::ENOTTY);
                    }
                }
                Ok(())
            }

            /// The "encoder": each queued frame becomes a packet (its own
            /// bytes, cut to the coded buffer) in the next queued CAPTURE
            /// buffer; once stopped and out of frames, an empty LAST buffer.
            fn run(&mut self) {
                if !(self.encode && self.output.streaming && self.capture.streaming) {
                    return;
                }
                while !self.frames.is_empty() || (self.stopping && !self.last_sent) {
                    let Some(&index) = self.capture.queued.front() else {
                        return;
                    };
                    let (offset, len) = self.capture.bufs[index as usize];
                    let mut done = Done {
                        index,
                        bytesused: 0,
                        flags: BUF_FLAG_LAST,
                        timestamp: [0; 2],
                        sequence: self.sequence,
                    };
                    if let Some(frame) = self.frames.pop_front() {
                        let data = &frame.data[..frame.data.len().min(len as usize)];
                        self.memfd.write_all_at(data, offset.into()).unwrap();
                        done.bytesused = data.len() as u32;
                        done.flags = if self.sequence == 0 {
                            BUF_FLAG_KEYFRAME
                        } else {
                            BUF_FLAG_PFRAME
                        };
                        done.timestamp = frame.timestamp;
                        self.sequence += 1;
                        self.output.queued.retain(|&i| i != frame.index);
                        self.done_output.push_back(frame.index);
                    } else {
                        self.last_sent = true;
                    }
                    self.capture.queued.pop_front();
                    self.done_capture.push_back(done);
                }
            }

            fn poll(&mut self, pfd: &mut libc::pollfd, ms: i32) -> libc::c_int {
                self.log
                    .push(call("poll", 0, pfd.events as u16 as u32, ms.into()));
                let revents = match self.polls.pop_front() {
                    Some(Err(errno)) => {
                        set_errno(errno);
                        return -1;
                    }
                    Some(Ok(revents)) => revents,
                    None => {
                        let mut ready = 0;
                        if !self.done_capture.is_empty() || self.last_sent {
                            ready |= libc::POLLIN;
                        }
                        if !self.done_output.is_empty() {
                            ready |= libc::POLLOUT;
                        }
                        ready & pfd.events
                    }
                };
                pfd.revents = revents;
                (revents != 0).into()
            }
        }

        /// What `xioctl` calls instead of ioctl(2) when this returns `Some`:
        /// the ioctl's return value, with errno set on -1.
        ///
        /// # Safety
        /// `arg` must point at the struct `req` is issued with.
        pub(in crate::v4l2) unsafe fn ioctl(
            fd: RawFd,
            req: u32,
            arg: *mut u8,
        ) -> Option<libc::c_int> {
            KERNEL.with(|k| {
                let mut k = k.borrow_mut();
                let k = k.as_mut().filter(|k| k.owns(fd))?;
                // SAFETY: fcntl(F_GETFL) only reads the descriptor's flags.
                k.nonblocking = unsafe { libc::fcntl(fd, libc::F_GETFL) } & libc::O_NONBLOCK != 0;
                // SAFETY: the caller's contract is this function's.
                Some(match unsafe { k.ioctl(req, arg) } {
                    Ok(()) => 0,
                    Err(errno) => {
                        set_errno(errno);
                        -1
                    }
                })
            })
        }

        /// What [`wait`] calls instead of poll(2) when this returns `Some`:
        /// poll's return value, with `revents` filled or errno set.
        pub(super) fn poll(pfd: &mut libc::pollfd, ms: i32) -> Option<libc::c_int> {
            KERNEL.with(|k| {
                let mut k = k.borrow_mut();
                let k = k.as_mut().filter(|k| k.owns(pfd.fd))?;
                Some(k.poll(pfd, ms))
            })
        }

        /// Installs the fake for the current thread until it is dropped. Drop
        /// the `Encoder` first, so the ioctls of its `Drop` are answered too.
        pub struct FakeKernel(());

        impl FakeKernel {
            pub fn install() -> Self {
                KERNEL.with(|k| {
                    let old = k.borrow_mut().replace(State::new());
                    assert!(old.is_none(), "a FakeKernel is already installed");
                });
                FakeKernel(())
            }

            /// Inspects or scripts the fake.
            pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
                KERNEL.with(|k| f(k.borrow_mut().as_mut().unwrap()))
            }

            /// The calls logged so far; the log starts again empty.
            pub fn take_log(&self) -> Vec<Call> {
                self.with(|k| std::mem::take(&mut k.log))
            }

            /// The "device node" as a path for [`Encoder::open`].
            pub fn path(&self) -> String {
                self.with(|k| format!("/proc/self/fd/{}", k.memfd.as_raw_fd()))
            }

            /// The "device node" already open, for `Encoder::from_file`.
            pub fn file(&self) -> File {
                self.with(|k| k.memfd.try_clone().unwrap())
            }
        }

        impl Drop for FakeKernel {
            fn drop(&mut self) {
                KERNEL.with(|k| k.borrow_mut().take());
            }
        }
    }
}
