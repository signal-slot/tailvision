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
            let description = CStr::from_bytes_until_nul(&desc.description)
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(FormatDescription {
                fourcc: FourCC(desc.pixelformat.to_le_bytes()),
                description,
            });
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
            // SAFETY: the driver filled whichever union member `typ` names.
            unsafe {
                if fs.typ == FRMSIZE_TYPE_DISCRETE {
                    out.push((fs.size.discrete.width, fs.size.discrete.height));
                } else {
                    out.push((fs.size.stepwise.max_width, fs.size.stepwise.max_height));
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Requests a capture format and returns what the driver actually chose.
    pub fn set_format(&self, width: u32, height: u32, fourcc: FourCC) -> io::Result<PixFormat> {
        // SAFETY: all-zero is a valid Format.
        let mut f: Format = unsafe { zeroed() };
        f.typ = BUF_TYPE_VIDEO_CAPTURE;
        f.fmt.pix = PixFormat {
            width,
            height,
            pixelformat: fourcc.code(),
            ..Default::default()
        };
        // SAFETY: f matches the ioctl's argument type.
        unsafe { xioctl(self.fd(), VIDIOC_S_FMT, &mut f)? };
        // SAFETY: for a capture type the driver fills `pix`.
        Ok(unsafe { f.fmt.pix })
    }

    pub fn start_stream(&self, buffer_count: u32) -> io::Result<Stream<'_>> {
        let mut req = RequestBuffers {
            count: buffer_count,
            typ: BUF_TYPE_VIDEO_CAPTURE,
            memory: MEMORY_MMAP,
            capabilities: 0,
            flags: 0,
            reserved: [0; 3],
        };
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
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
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
        let mut req = RequestBuffers {
            count: 0,
            typ: BUF_TYPE_VIDEO_CAPTURE,
            memory: MEMORY_MMAP,
            capabilities: 0,
            flags: 0,
            reserved: [0; 3],
        };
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
            let r = unsafe { libc::poll(&mut pfd, 1, ms) };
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
    }
}
