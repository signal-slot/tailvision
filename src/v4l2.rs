//! A minimal V4L2 capture layer: just the handful of ioctls needed to grab a
//! frame with memory-mapped buffers. Hand-written so the crate cross-compiles
//! without libclang/bindgen.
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
use std::time::Duration;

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
    /// The kernel's `struct timeval` is two `long`s (8 bytes on 32-bit ARM,
    /// 16 on 64-bit) whatever libc's time_t is. We never read it.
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

/// Issues an ioctl, retrying on EINTR.
unsafe fn xioctl<T>(fd: i32, req: u32, arg: *mut T) -> io::Result<()> {
    loop {
        // SAFETY: the caller passes a pointer to a properly sized struct for `req`.
        let r = unsafe { libc::ioctl(fd, req as _, arg) };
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
        let mut out = Vec::new();
        for index in 0.. {
            // SAFETY: all-zero is a valid FmtDesc.
            let mut desc: FmtDesc = unsafe { zeroed() };
            desc.index = index;
            desc.typ = BUF_TYPE_VIDEO_CAPTURE;
            // SAFETY: desc matches the ioctl's argument type.
            match unsafe { xioctl(self.fd(), VIDIOC_ENUM_FMT, &mut desc) } {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => break,
                Err(e) => return Err(e),
            }
            out.push(format_description(&desc));
        }
        Ok(out)
    }

    /// Discrete frame sizes for a pixel format. Stepwise/continuous ranges are
    /// reported by their maximum.
    pub fn enum_framesizes(&self, fourcc: FourCC) -> io::Result<Vec<(u32, u32)>> {
        let mut out = Vec::new();
        for index in 0.. {
            // SAFETY: all-zero is a valid FrmSizeEnum.
            let mut fs: FrmSizeEnum = unsafe { zeroed() };
            fs.index = index;
            fs.pixel_format = fourcc.code();
            // SAFETY: fs matches the ioctl's argument type.
            match unsafe { xioctl(self.fd(), VIDIOC_ENUM_FRAMESIZES, &mut fs) } {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EINVAL) => break,
                Err(e) => return Err(e),
            }
            let (size, more) = frame_size(&fs);
            out.push(size);
            if !more {
                break;
            }
        }
        Ok(out)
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
        let mut pfd = libc::pollfd {
            fd: self.dev.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = poll_timeout_ms(timeout);
        loop {
            // SAFETY: pfd is a valid pollfd array of length 1.
            let r = unsafe { libc::poll(&mut pfd, 1, ms) };
            if r > 0 {
                break;
            }
            if r == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for a frame",
                ));
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINTR) {
                return Err(err);
            }
        }

        let mut buf = new_buffer(0);
        // SAFETY: buf matches the ioctl's argument type.
        unsafe { xioctl(self.dev.fd(), VIDIOC_DQBUF, &mut buf)? };
        let (p, used) = match frame_span(&self.maps, buf.index, buf.bytesused) {
            Ok(span) => span,
            Err(e) => {
                // Hand the buffer back so the queue does not shrink, then report.
                // SAFETY: buf still describes the buffer we just dequeued.
                let _ = unsafe { xioctl(self.dev.fd(), VIDIOC_QBUF, &mut buf) };
                return Err(e);
            }
        };
        // SAFETY: frame_span checked that `used` lies within this buffer's mapping,
        // which stays valid until munmap in Drop.
        let data = unsafe { std::slice::from_raw_parts(p, used) };
        let result = f(data);
        // SAFETY: buf still describes the buffer we just dequeued.
        unsafe { xioctl(self.dev.fd(), VIDIOC_QBUF, &mut buf)? };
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
        // A fake stream over /dev/null with one anonymous mapping standing in
        // for a driver buffer: /dev/null polls readable, DQBUF fails.
        let dev = null_device();
        let len = 4096;
        // SAFETY: a fresh anonymous private mapping.
        let p = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        assert_ne!(p, libc::MAP_FAILED);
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
        // Drop: STREAMOFF and REQBUFS(0) fail quietly, the mapping goes away.
        drop(stream);
        // SAFETY: probing the address range the stream just unmapped.
        let r = unsafe { libc::msync(p, len, libc::MS_ASYNC) };
        assert_eq!(r, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ENOMEM)
        );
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
}
