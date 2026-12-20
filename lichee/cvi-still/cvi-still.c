// SPDX-License-Identifier: MIT
/*
 * cvi-still: one JPEG from a Raspberry Pi Camera Module 3 (IMX708) on a
 * LicheeRV Nano (SOPHGO SG2002), through the SoC's own ISP.
 *
 * It takes the subset of rpicam-still's arguments that tailvision uses and
 * answers the same way (JPEG on stdout, metadata as JSON), so tailvision
 * runs it in place of rpicam-still (src/libcamera.rs, --csi-still):
 *
 *   cvi-still --list-cameras
 *   cvi-still --nopreview --encoding jpg --output - --timeout 1500
 *             [--quality 85] [--width W --height H]
 *             [--shutter US] [--gain G] [--awbgains R,B]
 *             [--autofocus-mode manual --lens-position DPT]
 *             [--autofocus-on-capture]
 *             [--metadata FILE --metadata-format json]
 *             [--hflip] [--vflip]
 *
 * Specific to this board: --mclk N (give the module the SoC's camera clock
 * N, for modules without an oscillator), --i2c-bus N (4), --lanes C,D0,D1 (2,4,3: clock and
 * data lanes on the 22-pin connector, Pi camera cable), --pn-swap a,b,c.
 * --regs FILE: the sensor's register settings (imx708.regs, GPL-2.0, kept
 * out of this program; default /usr/share/cvi-still/imx708.regs).
 * The frame is the sensor's 2x2 binned 2304x1296; --width/--height are
 * accepted and ignored (tailvision reads the size from the JPEG).
 * --mode wide|fast picks the sensor mode, for stills and video alike:
 *   wide  2304x1296, the whole sensor binned 2x2; up to 56.02 fps. The
 *         default.
 *   fast  1536x864, the central two thirds of that picture at the same
 *         scale (pixels 384..1919 by 216..1079 of the wide frame); up to
 *         120.12 fps.
 * A size names a mode too (1536x864, or 1536:864 as rpicam's --mode).
 *
 * Video (--codec h264, as rpicam-vid; for tailvision's `record`):
 *
 *   cvi-still --codec h264 --output - --timeout MS [--mode wide|fast]
 *             [--framerate F] [--width W --height H] [--roi X,Y,W,H] [--bitrate BPS]
 *             [--intra N] [--full-exposure] [--shutter US] [--gain G]
 *             [--awbgains R,B] [--analysis X,Y,W,H] [--analysis-max W,H]
 *             [--hflip] [--vflip] [--lens-position DPT] and the board's
 *
 * H.264 from the SoC's encoder, and with --analysis a small luma picture
 * of a part of every frame, as records on stdout (or in --output FILE).
 * --timeout counts from the first frame delivered.
 *   --framerate F   the sensor's frame rate, 30 by default, up to 56.02 in
 *                   the wide mode (shortest frame: 1336 lines of 7824 pixels
 *                   at 585.6 MHz) and 120.12 in the fast one (904 lines of
 *                   5216 at 566.4 MHz). More is clamped; the info record
 *                   says so.
 *   --roi X,Y,W,H   the part of the mode's frame to record, as fractions
 *                   (0..1) of it.
 *   --width, --height  the encoded size, multiples of 16; the crop is
 *                   scaled to it. Without them the crop is encoded as it
 *                   is (cut to multiples of 16), unless that is more than
 *                   the encoder keeps up with (about 145 Mpixel/s:
 *                   2304x1296 up to 48 fps; above 60 fps less, 912x512 at
 *                   120 fps); then it is scaled down to fit, to 1920 wide
 *                   at most (wider scaled pictures come out damaged).
 *   --bitrate BPS   4000000 by default, constant bit rate.
 *   --intra N       frames between IDR frames; one second by default.
 *   --full-exposure the exposure stays at the frame period less the
 *                   sensor's margin (48 lines, 0.64 ms) and auto exposure
 *                   works with the gain alone (--gain fixes that too), so
 *                   nothing shorter than a frame falls between two
 *                   exposures. Overrides --shutter.
 *   --analysis X,Y,W,H  in pixels of the mode's frame (in the wide mode the
 *                   still's coordinates; in the fast mode those less
 *                   384,216): this region, scaled down by the VPSS to
 *                   fit --analysis-max W,H (320,240) with its shape kept,
 *                   goes out as 8-bit luma for every frame.
 *
 * The stream is a sequence of records, each a 24-byte header and a payload;
 * all numbers little endian:
 *
 *   0   4  "TVR1"
 *   4   1  type
 *   5   3  zero
 *   8   4  frame number: the VI's frame counter, so a lost frame is a gap
 *   12  4  payload length
 *   16  8  time stamp of the VI frame in microseconds (monotonic clock)
 *
 *   type 1  one H.264 access unit, Annex B (start codes), SPS and PPS
 *           before every IDR slice
 *   type 2  analysis frame: u16 width, u16 height, width * height luma
 *           bytes, rows top to bottom without padding
 *   type 3  info, JSON, once before the first frame (number and time 0):
 *           {"mode":"2304x1296","origin":[x,y],"width":W,"height":H,"fps":F,
 *            "frame_period_us":N,"exposure_us":N,"full_exposure":bool,
 *            "roi":[x,y,w,h],"analysis":[x,y,w,h,aw,ah] or null,
 *            "max_fps":F, "requested_fps":F,"fps_clamped":bool,
 *            "exposure_margin_us":N,"frame_lines":N,"exposure_lines":N,
 *            "gain":G,"bitrate":N,"intra":N}
 *           mode: the sensor mode's frame; origin: where its top left
 *           pixel lies in the wide mode's 2304x1296 frame ([0,0] or
 *           [384,216]). width, height: the encoded size. roi and analysis:
 *           pixels of the mode's frame, as used; aw, ah: the analysis frames'
 *           size. exposure_us, gain: what the sensor has at the first frame
 *           (auto exposure goes on unless --shutter/--gain/--full-exposure
 *           hold it).
 *   type 4  end, JSON, last (number and time 0):
 *           {"frames":N,"dropped":N,"encoder_errors":N,"elapsed_ms":N,
 *            "analysis_frames":N,"stopped":bool}
 *           frames: H.264 frames attempted; dropped: frames the camera
 *           made that were not recorded (gaps in the numbers); elapsed_ms:
 *           first to last frame plus one period; stopped: ended by a signal.
 *
 * A type 1 and a type 2 record with the same frame number come from the
 * same frame. Errors go to stderr with a non-zero exit status; a recording
 * stopped by SIGTERM or SIGINT ends with its end record and status 0. A
 * stream without an end record is incomplete.
 */
#include <errno.h>
#include <fcntl.h>
#include <getopt.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <time.h>
#include <unistd.h>
#include <linux/i2c-dev.h>

#include "cvi_comm_vb.h"
#include <linux/cvi_comm_venc.h>
#include <linux/cvi_comm_vi.h>
#include <linux/cvi_comm_video.h>
#include <linux/cvi_comm_vpss.h>

#include "cvi_ae.h"
#include "cvi_awb.h"
#include "cvi_buffer.h"
#include "cvi_isp.h"
#include "cvi_mipi.h"
#include "cvi_sys.h"
#include "cvi_vb.h"
#include "cvi_venc.h"
#include "cvi_vi.h"
#include "cvi_vpss.h"

#include "imx708.h"
#include "vcm.h"

#define PIPE 0
#define DEV 0
#define CHN 0
#define VENC_CHN 0
/* Video mode: one VPSS group fed by the VI channel; its channel 0 is the
 * picture that is encoded, channel 1 the small analysis picture. */
#define VPSS_GRP 0
#define VPSS_VIDEO 0
#define VPSS_ANALYSIS 1
#define VIDEO_BITRATE 4000000 /* --bitrate's default, bit/s (constant bit rate) */

struct opts {
	int list_cameras;
	const char *output;
	int timeout_ms;
	int quality;
	unsigned shutter_us;
	float gain;
	float awb_r, awb_b;
	int manual_focus;
	float lens_position;
	int have_lens_position;
	int af_on_capture;
	const char *metadata;
	int hflip, vflip;
	int i2c_bus;
	short lanes[5];
	signed char pn_swap[5];
	int mclk;
	const char *regs;
	int verbose;
	/* Video mode (--codec h264). */
	int video;
	float framerate;
	int width, height;
	float roi[4];
	int have_roi;
	int bitrate;
	int intra;
	int full_exposure;
	int analysis[4];
	int have_analysis;
	int analysis_max[2];
};

/* What video mode works out from the options before the pipeline starts. */
struct video {
	float fps;        /* the sensor's rate, after clamping */
	int fps_clamped;
	RECT_S crop;      /* --roi in pixels of the sensor-output frame */
	int enc_w, enc_h; /* encoded size */
	RECT_S an;        /* --analysis */
	int an_w, an_h;   /* size of the analysis frames */
	int intra;
	int level;        /* the H.264 level the size and rate need, as level_idc */
	int vpss, bound, chn0, chn1, venc, recv; /* what video_stop() undoes */
};
static struct video g_vid;
/* The sensor's frame rate: 30 for stills, --framerate in video mode. */
static float g_fps = 30;
/* The sensor mode, --mode: the size of the frames the VI delivers. */
static const struct imx708_mode *g_mode;

static pthread_t g_isp_thread;
static int g_isp_running;
/* The real stdout: the SDK's libraries print chatter to fd 1, so fd 1 is
 * pointed at stderr and only the JPEG goes here. */
static FILE *g_stdout;
/* Set by SIGTERM or SIGINT. The capture stops at its next frame and tears
 * the pipeline down: a process that dies while the VI is streaming leaves
 * the kernel driver stuck (the process hangs in vb_qbuf until a reboot). */
static volatile sig_atomic_t g_stop;
/* Part of the frame autofocus judges: x, y, width, height as fractions of
 * the frame (--af-window). The middle by default. */
static float g_afwin[4] = {0.2f, 0.2f, 0.6f, 0.6f};

#define LOG(...) fprintf(stderr, "cvi-still: " __VA_ARGS__)

#define CHECK(call)                                                                              \
	do {                                                                                     \
		CVI_S32 r_ = (call);                                                             \
		if (r_ != CVI_SUCCESS) {                                                         \
			LOG("%s failed: %#x\n", #call, r_);                                       \
			return -1;                                                               \
		}                                                                                \
	} while (0)

static double now_s(void)
{
	struct timespec ts;

	clock_gettime(CLOCK_MONOTONIC, &ts);
	return ts.tv_sec + ts.tv_nsec / 1e9;
}

/* ---------------------------------------------------------------- args */

static int parse_list(const char *s, int *out, int max)
{
	int n = 0;
	char *end;

	while (*s && n < max) {
		out[n++] = (int)strtol(s, &end, 0);
		if (end == s)
			return -1;
		s = (*end == ',') ? end + 1 : end;
	}
	return n;
}

static void usage(void)
{
	fprintf(stderr,
		"usage: cvi-still [--list-cameras] [--output FILE|-] [--timeout MS] [--quality Q]\n"
		"                 [--shutter US] [--gain G] [--awbgains R,B]\n"
		"                 [--autofocus-mode manual|auto] [--lens-position DPT]\n"
		"                 [--autofocus-on-capture] [--metadata FILE] [--hflip] [--vflip]\n"
		"                 [--i2c-bus N] [--lanes C,D0,D1] [--pn-swap A,B,C] [--mclk N]\n"
		"                 [--regs FILE] [--verbose] [--af-window X,Y,W,H (fractions)]\n"
		"                 [--mode wide|fast]\n"
		"video: cvi-still --codec h264 --output FILE|- --timeout MS [--framerate F]\n"
		"                 [--width W --height H] [--roi X,Y,W,H (fractions)] [--bitrate BPS]\n"
		"                 [--intra FRAMES] [--full-exposure] [--analysis X,Y,W,H (pixels)]\n"
		"                 [--analysis-max W,H] and the options above\n");
}

enum {
	O_LIST = 256, O_NOPREVIEW, O_ENCODING, O_TIMEOUT, O_QUALITY, O_WIDTH, O_HEIGHT,
	O_SHUTTER, O_GAIN, O_AWBGAINS, O_AFMODE, O_LENSPOS, O_AFCAPTURE, O_METADATA,
	O_METAFMT, O_HFLIP, O_VFLIP, O_I2CBUS, O_LANES, O_PNSWAP, O_MCLK, O_REGS, O_VERBOSE, O_AFWIN,
	O_CODEC, O_FRAMERATE, O_ROI, O_BITRATE, O_INTRA, O_FULLEXP, O_ANALYSIS, O_ANALYSISMAX,
	O_MODE,
};

static int parse_args(int argc, char **argv, struct opts *o)
{
	static const struct option long_opts[] = {
		{"list-cameras", no_argument, 0, O_LIST},
		{"nopreview", no_argument, 0, O_NOPREVIEW},
		{"encoding", required_argument, 0, O_ENCODING},
		{"output", required_argument, 0, 'o'},
		{"timeout", required_argument, 0, O_TIMEOUT},
		{"quality", required_argument, 0, O_QUALITY},
		{"width", required_argument, 0, O_WIDTH},
		{"height", required_argument, 0, O_HEIGHT},
		{"shutter", required_argument, 0, O_SHUTTER},
		{"gain", required_argument, 0, O_GAIN},
		{"awbgains", required_argument, 0, O_AWBGAINS},
		{"autofocus-mode", required_argument, 0, O_AFMODE},
		{"lens-position", required_argument, 0, O_LENSPOS},
		{"autofocus-on-capture", no_argument, 0, O_AFCAPTURE},
		{"metadata", required_argument, 0, O_METADATA},
		{"metadata-format", required_argument, 0, O_METAFMT},
		{"hflip", no_argument, 0, O_HFLIP},
		{"vflip", no_argument, 0, O_VFLIP},
		{"i2c-bus", required_argument, 0, O_I2CBUS},
		{"lanes", required_argument, 0, O_LANES},
		{"pn-swap", required_argument, 0, O_PNSWAP},
		{"mclk", required_argument, 0, O_MCLK},
		{"regs", required_argument, 0, O_REGS},
		{"verbose", no_argument, 0, O_VERBOSE},
		{"af-window", required_argument, 0, O_AFWIN},
		{"codec", required_argument, 0, O_CODEC},
		{"framerate", required_argument, 0, O_FRAMERATE},
		{"roi", required_argument, 0, O_ROI},
		{"bitrate", required_argument, 0, O_BITRATE},
		{"intra", required_argument, 0, O_INTRA},
		{"full-exposure", no_argument, 0, O_FULLEXP},
		{"analysis", required_argument, 0, O_ANALYSIS},
		{"analysis-max", required_argument, 0, O_ANALYSISMAX},
		{"mode", required_argument, 0, O_MODE},
		{0, 0, 0, 0},
	};
	int c, v[5];

	memset(o, 0, sizeof(*o));
	g_mode = imx708_mode();
	o->output = "-";
	o->timeout_ms = 1500;
	o->quality = 93;
	o->i2c_bus = 4;
	o->regs = IMX708_REGS_PATH;
	o->lanes[0] = 2, o->lanes[1] = 4, o->lanes[2] = 3, o->lanes[3] = -1, o->lanes[4] = -1;
	o->framerate = 30;
	o->bitrate = VIDEO_BITRATE;
	o->analysis_max[0] = 320, o->analysis_max[1] = 240;
	while ((c = getopt_long(argc, argv, "o:t:q:n", long_opts, NULL)) != -1) {
		switch (c) {
		case O_LIST:
			o->list_cameras = 1;
			break;
		case O_NOPREVIEW:
		case 'n':
			break;
		/* Stills ignore the size; video encodes at it. */
		case O_WIDTH:
			o->width = atoi(optarg);
			break;
		case O_HEIGHT:
			o->height = atoi(optarg);
			break;
		case O_CODEC:
			if (strcmp(optarg, "h264")) {
				LOG("only --codec h264\n");
				return -1;
			}
			o->video = 1;
			break;
		case O_FRAMERATE:
			o->framerate = strtof(optarg, NULL);
			if (!(o->framerate >= 1)) {
				LOG("--framerate F: at least 1\n");
				return -1;
			}
			break;
		case O_ROI:
			/* Written so that NaN fails every test. */
			if (sscanf(optarg, "%f,%f,%f,%f", &o->roi[0], &o->roi[1], &o->roi[2],
				   &o->roi[3]) != 4 ||
			    !(o->roi[0] >= 0 && o->roi[1] >= 0 && o->roi[2] > 0 && o->roi[3] > 0 &&
			      o->roi[0] + o->roi[2] <= 1.001f && o->roi[1] + o->roi[3] <= 1.001f)) {
				LOG("--roi X,Y,W,H: fractions of the frame\n");
				return -1;
			}
			o->have_roi = 1;
			break;
		case O_BITRATE:
			o->bitrate = atoi(optarg);
			break;
		case O_INTRA:
			o->intra = atoi(optarg);
			break;
		case O_FULLEXP:
			o->full_exposure = 1;
			break;
		case O_ANALYSIS:
			if (parse_list(optarg, o->analysis, 4) != 4 || o->analysis[0] < 0 ||
			    o->analysis[1] < 0 || o->analysis[2] <= 0 || o->analysis[3] <= 0) {
				LOG("--analysis X,Y,W,H: pixels of the frame\n");
				return -1;
			}
			o->have_analysis = 1;
			break;
		case O_MODE:
			if (!imx708_set_mode(optarg)) {
				LOG("--mode %s: the modes are %s\n", optarg, imx708_mode_names());
				return -1;
			}
			g_mode = imx708_mode();
			break;
		case O_ANALYSISMAX:
			if (parse_list(optarg, o->analysis_max, 2) != 2 || o->analysis_max[0] < 32 ||
			    o->analysis_max[1] < 32) {
				LOG("--analysis-max W,H: at least 32,32\n");
				return -1;
			}
			break;
		case O_ENCODING:
			if (strcmp(optarg, "jpg") && strcmp(optarg, "jpeg")) {
				LOG("only --encoding jpg\n");
				return -1;
			}
			break;
		case 'o':
			o->output = optarg;
			break;
		case 't':
		case O_TIMEOUT:
			o->timeout_ms = atoi(optarg);
			break;
		case 'q':
		case O_QUALITY:
			o->quality = atoi(optarg);
			break;
		case O_SHUTTER:
			o->shutter_us = (unsigned)strtoul(optarg, NULL, 0);
			break;
		case O_GAIN:
			o->gain = strtof(optarg, NULL);
			if (!isfinite(o->gain)) {
				LOG("--gain G\n");
				return -1;
			}
			break;
		case O_AWBGAINS:
			if (sscanf(optarg, "%f,%f", &o->awb_r, &o->awb_b) != 2 || !isfinite(o->awb_r) ||
			    !isfinite(o->awb_b)) {
				LOG("--awbgains R,B\n");
				return -1;
			}
			break;
		case O_AFMODE:
			o->manual_focus = !strcmp(optarg, "manual");
			break;
		case O_LENSPOS:
			o->lens_position = strtof(optarg, NULL);
			if (!isfinite(o->lens_position)) {
				LOG("--lens-position DPT\n");
				return -1;
			}
			o->have_lens_position = 1;
			break;
		case O_AFCAPTURE:
			o->af_on_capture = 1;
			break;
		case O_METADATA:
			o->metadata = optarg;
			break;
		case O_METAFMT:
			if (strcmp(optarg, "json")) {
				LOG("only --metadata-format json\n");
				return -1;
			}
			break;
		case O_HFLIP:
			o->hflip = 1;
			break;
		case O_VFLIP:
			o->vflip = 1;
			break;
		case O_I2CBUS:
			o->i2c_bus = atoi(optarg);
			break;
		case O_LANES: {
			int n = parse_list(optarg, v, 5);

			if (n < 2) {
				LOG("--lanes CLOCK,D0[,D1...]\n");
				return -1;
			}
			for (int i = 0; i < 5; i++)
				o->lanes[i] = i < n ? v[i] : -1;
			break;
		}
		case O_PNSWAP: {
			int n = parse_list(optarg, v, 5);

			if (n < 0) {
				LOG("--pn-swap A,B,C\n");
				return -1;
			}
			for (int i = 0; i < 5; i++)
				o->pn_swap[i] = i < n ? (signed char)v[i] : 0;
			break;
		}
		case O_REGS:
			o->regs = optarg;
			break;
		case O_MCLK:
			o->mclk = atoi(optarg) + 1;
			break;
		case O_AFWIN: {
			float a[4];

			/* Written so that NaN fails every test. */
			if (sscanf(optarg, "%f,%f,%f,%f", &a[0], &a[1], &a[2], &a[3]) != 4 ||
			    !(a[0] >= 0 && a[1] >= 0 && a[2] > 0.02f && a[3] > 0.02f &&
			      a[0] + a[2] <= 1.001f && a[1] + a[3] <= 1.001f)) {
				LOG("--af-window X,Y,W,H: fractions of the frame\n");
				return -1;
			}
			memcpy(g_afwin, a, sizeof(a));
			break;
		}
		case O_VERBOSE:
			o->verbose = 1;
			break;
		default:
			usage();
			return -1;
		}
	}
	if (optind < argc) {
		LOG("unexpected argument %s\n", argv[optind]);
		usage();
		return -1;
	}
	if (o->quality < 1)
		o->quality = 1;
	if (o->quality > 99)
		o->quality = 99;
	return 0;
}

/* ------------------------------------------------------------ pipeline */

static void *isp_thread(void *arg)
{
	(void)arg;
	prctl(PR_SET_NAME, "ISP0_RUN", 0, 0, 0);
	CVI_ISP_Run(PIPE);
	return NULL;
}

static void video_vb_config(VB_CONFIG_S *vb);
static int video_start(const struct opts *o);
static void video_stop(void);

static int sys_init(const struct opts *o)
{
	VB_CONFIG_S vb;
	CVI_U32 blk = COMMON_GetPicBufferSize(g_mode->width, g_mode->height, PIXEL_FORMAT_NV21,
					       DATA_BITWIDTH_8, COMPRESS_MODE_NONE, DEFAULT_ALIGN);

	CVI_SYS_Exit();
	CVI_VB_Exit();
	memset(&vb, 0, sizeof(vb));
	vb.u32MaxPoolCnt = 1;
	vb.astCommPool[0].u32BlkSize = blk;
	vb.astCommPool[0].u32BlkCnt = 3;
	vb.astCommPool[0].enRemapMode = VB_REMAP_MODE_CACHED;
	if (o->video)
		video_vb_config(&vb);
	CHECK(CVI_VB_SetConfig(&vb));
	CHECK(CVI_VB_Init());
	CHECK(CVI_SYS_Init());
	CVI_VI_SetDevNum(1);
	return 0;
}

static int sensor_start(const struct opts *o)
{
	ISP_SNS_OBJ_S *sns = &stSnsImx708_Obj;
	ISP_INIT_ATTR_S init = {0};
	ISP_SNS_COMMBUS_U bus = {.s8I2cDev = (CVI_S8)o->i2c_bus};
	RX_INIT_ATTR_S rx = {0};
	ALG_LIB_S ae = {.s32Id = PIPE}, awb = {.s32Id = PIPE};
	ISP_SENSOR_EXP_FUNC_S f;
	ISP_CMOS_SENSOR_IMAGE_MODE_S mode = {
		.u16Width = g_mode->width, .u16Height = g_mode->height, .f32Fps = g_fps};

	strncpy(ae.acLibName, CVI_AE_LIB_NAME, sizeof(ae.acLibName));
	strncpy(awb.acLibName, CVI_AWB_LIB_NAME, sizeof(awb.acLibName));
	init.enGainMode = SNS_GAIN_MODE_SHARE;
	CHECK(sns->pfnSetInit(PIPE, &init));
	CHECK(sns->pfnSetBusInfo(PIPE, bus));
	rx.MipiDev = 0;
	for (int i = 0; i < 5; i++) {
		rx.as16LaneId[i] = o->lanes[i];
		rx.as8PNSwap[i] = o->pn_swap[i];
	}
	/* The Pi camera has its own oscillator; other modules need a clock
	 * from the SoC (--mclk N: camera clock N, 24 MHz). */
	rx.stMclkAttr.bMclkEn = o->mclk ? CVI_TRUE : CVI_FALSE;
	rx.stMclkAttr.u8Mclk = o->mclk ? o->mclk - 1 : 0;
	CHECK(sns->pfnPatchRxAttr(&rx));
	CHECK(sns->pfnRegisterCallback(PIPE, &ae, &awb));
	sns->pfnExpSensorCb(&f);
	CHECK(f.pfn_cmos_set_image_mode(PIPE, &mode));
	CHECK(f.pfn_cmos_set_wdr_mode(PIPE, WDR_MODE_NONE));
	return 0;
}

static int vi_dev_start(void)
{
	VI_DEV_ATTR_S a;

	memset(&a, 0, sizeof(a));
	a.enIntfMode = VI_MODE_MIPI;
	a.enWorkMode = VI_WORK_MODE_1Multiplex;
	a.enScanMode = VI_SCAN_PROGRESSIVE;
	for (int i = 0; i < (int)VI_MAX_ADCHN_NUM; i++)
		a.as32AdChnId[i] = -1;
	a.enDataSeq = VI_DATA_SEQ_YUYV;
	a.stSynCfg.enVsync = VI_VSYNC_PULSE;
	a.stSynCfg.enVsyncNeg = VI_VSYNC_NEG_LOW;
	a.stSynCfg.enHsync = VI_HSYNC_VALID_SINGNAL;
	a.stSynCfg.enHsyncNeg = VI_HSYNC_NEG_HIGH;
	a.stSynCfg.enVsyncValid = VI_VSYNC_VALID_SIGNAL;
	a.stSynCfg.enVsyncValidNeg = VI_VSYNC_VALID_NEG_HIGH;
	a.stSynCfg.stTimingBlank.u32HsyncAct = g_mode->width;
	a.stSynCfg.stTimingBlank.u32VsyncVact = g_mode->height;
	a.enInputDataType = VI_DATA_TYPE_RGB;
	a.stSize.u32Width = g_mode->width;
	a.stSize.u32Height = g_mode->height;
	a.stWDRAttr.enWDRMode = WDR_MODE_NONE;
	a.stWDRAttr.u32CacheLine = g_mode->height;
	a.enBayerFormat = BAYER_FORMAT_RG;
	a.snrFps = (CVI_U32)g_fps;
	CHECK(CVI_VI_SetDevAttr(DEV, &a));
	CHECK(CVI_VI_EnableDev(DEV));
	return 0;
}

static int mipi_start(void)
{
	SNS_COMBO_DEV_ATTR_S rx;
	ISP_SNS_OBJ_S *sns = &stSnsImx708_Obj;

	sns->pfnGetRxAttr(PIPE, &rx);
	/* Power the module off long enough that it really resets. */
	CHECK(CVI_MIPI_SetSensorReset(rx.devno, 1));
	usleep(50000);
	CHECK(CVI_MIPI_SetMipiReset(rx.devno, 1));
	CHECK(CVI_MIPI_SetMipiAttr(PIPE, (CVI_VOID *)&rx));
	CHECK(CVI_MIPI_SetSensorClock(rx.devno, 1));
	usleep(20);
	/* On the Pi camera the "reset" line is the module's power enable. */
	CHECK(CVI_MIPI_SetSensorReset(rx.devno, 0));
	usleep(10000);
	return 0;
}

static int vi_pipe_start(void)
{
	VI_PIPE_ATTR_S p;

	memset(&p, 0, sizeof(p));
	p.bYuvSkip = CVI_FALSE;
	p.u32MaxW = g_mode->width;
	p.u32MaxH = g_mode->height;
	p.enPixFmt = PIXEL_FORMAT_RGB_BAYER_12BPP;
	p.enBitWidth = DATA_BITWIDTH_12;
	p.stFrameRate.s32SrcFrameRate = -1;
	p.stFrameRate.s32DstFrameRate = -1;
	p.bNrEn = CVI_TRUE;
	p.enCompressMode = COMPRESS_MODE_NONE;
	CHECK(CVI_VI_CreatePipe(PIPE, &p));
	CHECK(CVI_VI_StartPipe(PIPE));
	return 0;
}

static int isp_start(void)
{
	ALG_LIB_S ae = {.s32Id = PIPE}, awb = {.s32Id = PIPE};
	ISP_BIND_ATTR_S bind;
	ISP_PUB_ATTR_S pub;
	ISP_STATISTICS_CFG_S st;

	strncpy(ae.acLibName, CVI_AE_LIB_NAME, sizeof(ae.acLibName));
	strncpy(awb.acLibName, CVI_AWB_LIB_NAME, sizeof(awb.acLibName));
	CHECK(CVI_AE_Register(PIPE, &ae));
	CHECK(CVI_AWB_Register(PIPE, &awb));
	memset(&bind, 0, sizeof(bind));
	snprintf(bind.stAeLib.acLibName, sizeof(bind.stAeLib.acLibName), "%s", CVI_AE_LIB_NAME);
	bind.stAeLib.s32Id = PIPE;
	snprintf(bind.stAwbLib.acLibName, sizeof(bind.stAwbLib.acLibName), "%s", CVI_AWB_LIB_NAME);
	bind.stAwbLib.s32Id = PIPE;
	bind.sensorId = 0;
	CHECK(CVI_ISP_SetBindAttr(PIPE, &bind));
	CHECK(CVI_ISP_MemInit(PIPE));

	memset(&pub, 0, sizeof(pub));
	pub.stWndRect.u32Width = g_mode->width;
	pub.stWndRect.u32Height = g_mode->height;
	pub.stSnsSize.u32Width = g_mode->width;
	pub.stSnsSize.u32Height = g_mode->height;
	pub.f32FrameRate = g_fps;
	pub.enBayer = BAYER_RGGB;
	pub.enWDRMode = WDR_MODE_NONE;
	CHECK(CVI_ISP_SetPubAttr(PIPE, &pub));

	memset(&st, 0, sizeof(st));
	CVI_ISP_GetStatisticsConfig(PIPE, &st);
	st.stAECfg.stCrop[0].bEnable = 0;
	st.stAECfg.stCrop[0].u16W = g_mode->width;
	st.stAECfg.stCrop[0].u16H = g_mode->height;
	memset(st.stAECfg.au8Weight, 1, sizeof(st.stAECfg.au8Weight));
	st.stWBCfg.u16ZoneRow = AWB_ZONE_ORIG_ROW;
	st.stWBCfg.u16ZoneCol = AWB_ZONE_ORIG_COLUMN;
	st.stWBCfg.stCrop.bEnable = 0;
	st.stWBCfg.stCrop.u16W = g_mode->width;
	st.stWBCfg.stCrop.u16H = g_mode->height;
	st.stWBCfg.u16BlackLevel = 0;
	st.stWBCfg.u16WhiteLevel = 4095;
	st.unKey.bit1FEAeGloStat = st.unKey.bit1FEAeLocStat = 1;
	st.unKey.bit1AwbStat1 = st.unKey.bit1AwbStat2 = 1;
	CHECK(CVI_ISP_SetStatisticsConfig(PIPE, &st));
	CHECK(CVI_ISP_Init(PIPE));
	return 0;
}

/* The ISP thread starts the sensor streaming, so it runs last: a channel
 * enabled after frames are already flowing never receives one. */
static int isp_run(void)
{
	struct sched_param sp = {.sched_priority = 80};
	pthread_attr_t ta;

	pthread_attr_init(&ta);
	pthread_attr_setschedpolicy(&ta, SCHED_RR);
	pthread_attr_setschedparam(&ta, &sp);
	pthread_attr_setinheritsched(&ta, PTHREAD_EXPLICIT_SCHED);
	if (pthread_create(&g_isp_thread, &ta, isp_thread, NULL) != 0 &&
	    pthread_create(&g_isp_thread, NULL, isp_thread, NULL) != 0) {
		LOG("cannot start the ISP thread\n");
		return -1;
	}
	g_isp_running = 1;
	return 0;
}

static int vi_chn_start(const struct opts *o)
{
	VI_CHN_ATTR_S c;

	memset(&c, 0, sizeof(c));
	c.stSize.u32Width = g_mode->width;
	c.stSize.u32Height = g_mode->height;
	c.enPixelFormat = PIXEL_FORMAT_NV21;
	c.enDynamicRange = DYNAMIC_RANGE_SDR8;
	c.enVideoFormat = VIDEO_FORMAT_LINEAR;
	c.enCompressMode = COMPRESS_MODE_NONE;
	c.bMirror = o->hflip ? CVI_TRUE : CVI_FALSE;
	c.bFlip = o->vflip ? CVI_TRUE : CVI_FALSE;
	c.u32Depth = 1;
	c.stFrameRate.s32SrcFrameRate = -1;
	c.stFrameRate.s32DstFrameRate = -1;
	c.u32BindVbPool = -1;
	CHECK(CVI_VI_SetChnAttr(PIPE, CHN, &c));
	CHECK(CVI_VI_EnableChn(PIPE, CHN));
	return 0;
}

/* In the order of the SDK's samples: ISP, then VI channel, pipe, device,
 * then the VI device file itself. */
static void pipeline_stop(void)
{
	ALG_LIB_S ae = {.s32Id = PIPE}, awb = {.s32Id = PIPE};

	strncpy(ae.acLibName, CVI_AE_LIB_NAME, sizeof(ae.acLibName));
	strncpy(awb.acLibName, CVI_AWB_LIB_NAME, sizeof(awb.acLibName));
	video_stop();
	if (g_isp_running) {
		CVI_ISP_Exit(PIPE);
		pthread_join(g_isp_thread, NULL);
		g_isp_running = 0;
	}
	CVI_AWB_UnRegister(PIPE, &awb);
	CVI_AE_UnRegister(PIPE, &ae);
	stSnsImx708_Obj.pfnStandby(PIPE);
	stSnsImx708_Obj.pfnUnRegisterCallback(PIPE, &ae, &awb);
	CVI_VI_DisableChn(PIPE, CHN);
	CVI_VI_StopPipe(PIPE);
	CVI_VI_DestroyPipe(PIPE);
	CVI_VI_DisableDev(DEV);
	CVI_SYS_VI_Close();
	CVI_SYS_Exit();
	CVI_VB_Exit();
}

static int pipeline_start(const struct opts *o)
{
	if (sys_init(o) || sensor_start(o) || vi_dev_start() || mipi_start())
		return -1;
	if (stSnsImx708_Obj.pfnSnsProbe(PIPE) != CVI_SUCCESS)
		return -1;
	if (vi_pipe_start() || isp_start() || vi_chn_start(o))
		return -1;
	if (o->video && video_start(o))
		return -1;
	if (isp_run())
		return -1;
	return 0;
}

/* ------------------------------------------------- exposure, AWB, focus */

/* A gain (1.0 = 1024) as a register value no larger than max: converting
 * a float beyond the integer type's range is undefined. */
static CVI_U32 gain_reg(float g, double max)
{
	double v = g * 1024.0 + 0.5;

	return (CVI_U32)(v > max ? max : v);
}

static int lock_exposure(const struct opts *o)
{
	ISP_EXPOSURE_ATTR_S e;
	ISP_WB_ATTR_S w;

	if (o->shutter_us || o->gain > 0) {
		CHECK(CVI_ISP_GetExposureAttr(PIPE, &e));
		e.enOpType = OP_TYPE_MANUAL;
		e.stManual.enExpTimeOpType = o->shutter_us ? OP_TYPE_MANUAL : OP_TYPE_AUTO;
		e.stManual.enAGainOpType = o->gain > 0 ? OP_TYPE_MANUAL : OP_TYPE_AUTO;
		e.stManual.enDGainOpType = OP_TYPE_MANUAL;
		e.stManual.enISPDGainOpType = OP_TYPE_MANUAL;
		if (o->shutter_us)
			e.stManual.u32ExpTime = o->shutter_us;
		if (o->gain > 0)
			e.stManual.u32AGain = gain_reg(o->gain, UINT32_MAX);
		e.stManual.u32DGain = 1024;
		e.stManual.u32ISPDGain = 1024;
		CHECK(CVI_ISP_SetExposureAttr(PIPE, &e));
	}
	if (o->awb_r > 0 && o->awb_b > 0) {
		CHECK(CVI_ISP_GetWBAttr(PIPE, &w));
		w.enOpType = OP_TYPE_MANUAL;
		w.stManual.u16Rgain = (CVI_U16)gain_reg(o->awb_r, UINT16_MAX);
		w.stManual.u16Grgain = 1024;
		w.stManual.u16Gbgain = 1024;
		w.stManual.u16Bgain = (CVI_U16)gain_reg(o->awb_b, UINT16_MAX);
		CHECK(CVI_ISP_SetWBAttr(PIPE, &w));
	}
	return 0;
}

/* Sharpness of the autofocus window: mean squared gradient of luma
 * averaged over 2x2 blocks (which keeps sensor noise at high gain from
 * passing for detail), divided by the window's mean brightness squared so
 * that AE still moving during the search does not pass for focus. */
static double sharpness(VIDEO_FRAME_INFO_S *f)
{
	VIDEO_FRAME_S *v = &f->stVFrame;
	CVI_U32 w = v->u32Width, h = v->u32Height, stride = v->u32Stride[0];
	CVI_U8 *y = CVI_SYS_MmapCache(v->u64PhyAddr[0], v->u32Length[0]);
	CVI_U32 x0 = (CVI_U32)(g_afwin[0] * w) & ~1u, y0 = (CVI_U32)(g_afwin[1] * h) & ~1u;
	CVI_U32 x1 = (CVI_U32)((g_afwin[0] + g_afwin[2]) * w) & ~1u;
	CVI_U32 y1 = (CVI_U32)((g_afwin[1] + g_afwin[3]) * h) & ~1u;
	double grad = 0, level = 0;
	long n = 0;

	if (!y)
		return 0;
	if (x1 > w - 4)
		x1 = (w - 4) & ~1u;
	if (y1 > h - 4)
		y1 = (h - 4) & ~1u;
	CVI_SYS_IonInvalidateCache(v->u64PhyAddr[0], y, v->u32Length[0]);
#define BLK(r, c) ((int)y[(size_t)(r) * stride + (c)] + y[(size_t)(r) * stride + (c) + 1] + \
		   y[(size_t)((r) + 1) * stride + (c)] + y[(size_t)((r) + 1) * stride + (c) + 1])
	for (CVI_U32 r = y0; r + 2 < y1; r += 2) {
		for (CVI_U32 c = x0; c + 2 < x1; c += 2) {
			int b = BLK(r, c), gx = BLK(r, c + 2) - b, gy = BLK(r + 2, c) - b;

			grad += (double)gx * gx + (double)gy * gy;
			level += b;
			n++;
		}
	}
#undef BLK
	CVI_SYS_Munmap(y, v->u32Length[0]);
	if (!n || level <= 0)
		return 0;
	level /= n;
	return grad / n / (level * level) * 1e6;
}

static double measure_at(int code, int frames)
{
	VIDEO_FRAME_INFO_S f;
	double s;

	vcm_set_code(code);
	/* Let the lens settle, drop the two frames that were (partly) exposed
	 * while it moved, and average `frames` of them (one is noisy at high
	 * gain). */
	usleep(20000);
	/* A missing frame or a signal ends the measurement at once: each wait
	 * is up to a second, and tailvision kills a capture that has not
	 * stopped 3 s after its SIGTERM (which leaves the VI driver stuck). */
	for (int i = 0; i < 2; i++) {
		if (g_stop || CVI_VI_GetChnFrame(PIPE, CHN, &f, 1000) != CVI_SUCCESS)
			return -1;
		CVI_VI_ReleaseChnFrame(PIPE, CHN, &f);
	}
	s = 0;
	for (int i = 0; i < frames; i++) {
		if (g_stop || CVI_VI_GetChnFrame(PIPE, CHN, &f, 1000) != CVI_SUCCESS)
			return -1;
		s += sharpness(&f) / frames;
		CVI_VI_ReleaseChnFrame(PIPE, CHN, &f);
	}
	return s;
}

/* Contrast autofocus: a coarse sweep over the whole range, a fine one
 * around the best position, and the peak of a parabola through the best
 * fine sample and its neighbours. The range reaches a little past the
 * tuning's infinity, where a module (or one pointing down, its lens
 * hanging on the spring) can find its far focus. Returns the VCM code, or
 * -1 when the search stopped because frames stopped coming or a signal
 * arrived (the lens is then wherever the search left it). */
#define AF_STEPS 16
#define AF_PAST_INFINITY 40
static int autofocus(int verbose)
{
	int lo = vcm_code_for(0) - AF_PAST_INFINITY, hi = vcm_code_for(vcm_max_dioptres());
	int best = lo, step = (hi - lo) / AF_STEPS;
	double best_s = -1;

	if (lo < 0)
		lo = 0;
	if (step < 4)
		step = 4;
	for (int c = lo; c <= hi && !g_stop; c += step) {
		double s = measure_at(c, 1);

		if (s < 0)
			return -1;
		if (verbose)
			LOG("af coarse %d: %.1f\n", c, s);
		if (s > best_s)
			best_s = s, best = c;
	}
	int fine = step / 4, from = best - step, to = best + step;
	int fc[16], nf = 0, fb = 0;
	double fs[16];

	if (from < lo)
		from = lo;
	if (to > hi)
		to = hi;
	best_s = -1;
	for (int c = from; c <= to && nf < 16 && !g_stop; c += fine) {
		fc[nf] = c;
		fs[nf] = measure_at(c, 2);
		if (fs[nf] < 0)
			return -1;
		if (verbose)
			LOG("af fine %d: %.1f\n", c, fs[nf]);
		if (fs[nf] > best_s)
			best_s = fs[nf], fb = nf;
		nf++;
	}
	best = nf ? fc[fb] : best;
	if (fb > 0 && fb < nf - 1) {
		double a = fs[fb - 1], b = fs[fb], c = fs[fb + 1], d = a - 2 * b + c;

		if (d < 0)
			best += (int)(0.5 * (a - c) / d * fine + (a > c ? -0.5 : 0.5));
	}
	if (verbose)
		LOG("af chose %d (%.2f dpt)\n", best, vcm_dioptres_for(best));
	vcm_set_code(best);
	return best;
}

/* -------------------------------------------------------------- output */

static int encode_jpeg(VIDEO_FRAME_INFO_S *frame, int quality, FILE *out)
{
	VENC_CHN_ATTR_S a;
	VENC_RECV_PIC_PARAM_S recv = {.s32RecvPicNum = 1};
	VENC_JPEG_PARAM_S jp;
	VENC_STREAM_S stream;
	VENC_CHN_STATUS_S status;
	int ret = -1;

	memset(&a, 0, sizeof(a));
	a.stVencAttr.enType = PT_JPEG;
	a.stVencAttr.u32MaxPicWidth = frame->stVFrame.u32Width;
	a.stVencAttr.u32MaxPicHeight = frame->stVFrame.u32Height;
	a.stVencAttr.u32PicWidth = frame->stVFrame.u32Width;
	a.stVencAttr.u32PicHeight = frame->stVFrame.u32Height;
	a.stVencAttr.u32BufSize = frame->stVFrame.u32Width * frame->stVFrame.u32Height;
	a.stVencAttr.bByFrame = CVI_TRUE;
	a.stVencAttr.stAttrJpege.bSupportDCF = CVI_FALSE;
	a.stVencAttr.stAttrJpege.enReceiveMode = VENC_PIC_RECEIVE_SINGLE;
	a.stGopAttr.enGopMode = VENC_GOPMODE_NORMALP;
	CHECK(CVI_VENC_CreateChn(VENC_CHN, &a));
	if (CVI_VENC_GetJpegParam(VENC_CHN, &jp) == CVI_SUCCESS) {
		jp.u32Qfactor = quality;
		CVI_VENC_SetJpegParam(VENC_CHN, &jp);
	}
	if (CVI_VENC_StartRecvFrame(VENC_CHN, &recv) != CVI_SUCCESS)
		goto destroy;
	if (CVI_VENC_SendFrame(VENC_CHN, frame, 2000) != CVI_SUCCESS) {
		LOG("CVI_VENC_SendFrame failed\n");
		goto stop;
	}
	if (CVI_VENC_QueryStatus(VENC_CHN, &status) != CVI_SUCCESS || !status.u32CurPacks)
		status.u32CurPacks = 8;
	memset(&stream, 0, sizeof(stream));
	stream.pstPack = calloc(status.u32CurPacks, sizeof(VENC_PACK_S));
	if (!stream.pstPack)
		goto stop;
	if (CVI_VENC_GetStream(VENC_CHN, &stream, 2000) != CVI_SUCCESS) {
		LOG("CVI_VENC_GetStream failed\n");
		free(stream.pstPack);
		goto stop;
	}
	ret = 0;
	for (CVI_U32 i = 0; i < stream.u32PackCount; i++) {
		VENC_PACK_S *p = &stream.pstPack[i];

		if (fwrite(p->pu8Addr + p->u32Offset, 1, p->u32Len - p->u32Offset, out) !=
		    p->u32Len - p->u32Offset)
			ret = -1;
	}
	CVI_VENC_ReleaseStream(VENC_CHN, &stream);
	free(stream.pstPack);
stop:
	CVI_VENC_StopRecvFrame(VENC_CHN);
destroy:
	CVI_VENC_ResetChn(VENC_CHN);
	CVI_VENC_DestroyChn(VENC_CHN);
	return ret;
}

static void write_metadata(const char *path, int lens_code)
{
	ISP_EXP_INFO_S e;
	ISP_WB_INFO_S w;
	FILE *f;

	if (!path)
		return;
	f = fopen(path, "w");
	if (!f) {
		LOG("metadata %s: %s\n", path, strerror(errno));
		return;
	}
	memset(&e, 0, sizeof(e));
	memset(&w, 0, sizeof(w));
	CVI_ISP_QueryExposureInfo(PIPE, &e);
	CVI_ISP_QueryWBInfo(PIPE, &w);
	fprintf(f, "{\n");
	fprintf(f, "    \"ExposureTime\": %u,\n", e.u32ExpTime);
	fprintf(f, "    \"AnalogueGain\": %.4f,\n", e.u32AGain / 1024.0);
	fprintf(f, "    \"DigitalGain\": %.4f,\n", e.u32ISPDGain / 1024.0);
	if (w.u16Grgain) {
		double g = (w.u16Grgain + w.u16Gbgain) / 2.0;

		fprintf(f, "    \"ColourGains\": [%.4f, %.4f],\n", w.u16Rgain / g, w.u16Bgain / g);
		fprintf(f, "    \"ColourTemperature\": %u,\n", w.u16ColorTemp);
	}
	if (lens_code >= 0)
		fprintf(f, "    \"LensPosition\": %.3f,\n", vcm_dioptres_for(lens_code));
	fprintf(f, "    \"ScalerCrop\": \"(%u, %u)/%ux%u\",\n", g_mode->crop_x, g_mode->crop_y,
		g_mode->crop_w, g_mode->crop_h);
	fprintf(f, "    \"SensorMode\": \"%dx%d binned\",\n", g_mode->width, g_mode->height);
	fprintf(f, "    \"Sensor\": \"%s\"\n", imx708_model_name());
	fprintf(f, "}\n");
	fclose(f);
}

static int capture(const struct opts *o)
{
	VIDEO_FRAME_INFO_S frame;
	FILE *out;
	int lens = -1, af = 0, ret;
	double start = now_s(), t0 = start;

	if (lock_exposure(o))
		return -1;
	/* The first frame takes about a second (the ISP starts the sensor and
	 * the channel skips the first frames); then AE and AWB converge until
	 * the settle time is up. The 4 s wait is taken a second at a time so
	 * that a SIGTERM is answered within tailvision's 3 s grace. */
	for (int i = 0;; i++) {
		if (g_stop) {
			LOG("stopped by a signal\n");
			return -1;
		}
		if (CVI_VI_GetChnFrame(PIPE, CHN, &frame, 1000) == CVI_SUCCESS)
			break;
		if (i == 3) {
			LOG("no frame from the camera (MIPI lanes %d,%d,%d?)\n", o->lanes[0],
			    o->lanes[1], o->lanes[2]);
			return -1;
		}
	}
	CVI_VI_ReleaseChnFrame(PIPE, CHN, &frame);
	if (o->verbose)
		LOG("first frame after %.2f s\n", now_s() - t0);
	/* The settle time counts from the first frame, as rpicam-still's
	 * --timeout does from the camera's start: AE needs frames to work on. */
	t0 = now_s();
	/* The lens: a given position, a contrast search (which needs
	 * frames), or the hyperfocal default. */
	if (vcm_open(o->i2c_bus, imx708_module_id()) == 0) {
		if (o->have_lens_position && (o->manual_focus || !o->af_on_capture))
			lens = vcm_code_for(o->lens_position), vcm_set_code(lens);
		else
			lens = vcm_code_for(VCM_DEFAULT_DIOPTRES), vcm_set_code(lens),
			af = o->af_on_capture;
	}
	/* The search runs while AE settles, within the settle time: its
	 * measure is divided by the brightness, so AE moving does not pass
	 * for focus. */
	if (af && !g_stop) {
		int c = autofocus(o->verbose);

		/* Search cut short: back to the default position; the wait
		 * below then reports the signal or the missing frames. */
		if (c >= 0)
			lens = c;
		else
			vcm_set_code(lens);
	}
	while ((now_s() - t0) * 1000 < o->timeout_ms) {
		if (g_stop) {
			LOG("stopped by a signal\n");
			return -1;
		}
		if (CVI_VI_GetChnFrame(PIPE, CHN, &frame, 1000) != CVI_SUCCESS) {
			LOG("%s\n", g_stop ? "stopped by a signal" : "the camera stopped sending frames");
			return -1;
		}
		CVI_VI_ReleaseChnFrame(PIPE, CHN, &frame);
	}
	if (g_stop) {
		LOG("stopped by a signal\n");
		return -1;
	}
	if (CVI_VI_GetChnFrame(PIPE, CHN, &frame, 1000) != CVI_SUCCESS) {
		LOG("no frame from the camera\n");
		return -1;
	}
	if (!strcmp(o->output, "-")) {
		out = g_stdout;
	} else {
		out = fopen(o->output, "wb");
		if (!out) {
			LOG("%s: %s\n", o->output, strerror(errno));
			CVI_VI_ReleaseChnFrame(PIPE, CHN, &frame);
			return -1;
		}
	}
	ret = encode_jpeg(&frame, o->quality, out);
	CVI_VI_ReleaseChnFrame(PIPE, CHN, &frame);
	if ((out != g_stdout ? fclose(out) : fflush(out)) != 0 && ret == 0) {
		LOG("write %s: %s\n", o->output, strerror(errno));
		ret = -1;
	}
	write_metadata(o->metadata, lens);
	if (o->verbose)
		LOG("done in %.2f s\n", now_s() - start);
	return ret;
}

/* --------------------------------------------------------------- video */

/*
 * Video mode: VI -> VPSS group -> channel 0 (--roi crop, scaled to the
 * encoded size) -> VENC H.264, and channel 1 (--analysis crop, scaled down)
 * whose luma goes out as it is. Both are taken from the VPSS here and
 * channel 0 is handed to the encoder frame by frame, so every record
 * carries the frame counter and time stamp of the VI frame it came from.
 * Nothing is buffered: a record is written as soon as it exists, and when
 * the reader is slower than the camera the VPSS drops frames, which shows
 * as gaps in the sequence numbers.
 */
#define VIDEO_SIZE_STEP 16    /* encoded width and height: multiples of this */
#define VIDEO_SIZE_MIN 128
#define VIDEO_SKIP_FRAMES 3   /* dropped at the start, see record() */
/* Frames the VPSS keeps for this program to take, per channel: one would
 * lose a frame whenever the loop is a frame late. */
#define VPSS_DEPTH 2
/* What the H.264 encoder keeps up with, in pixels a second. Measured:
 * 2304x1296 at 50 fps and 2176x1216 at 56 fps (148 Mpixel/s) lose no frame,
 * 2304x1296 at 53 fps (158 Mpixel/s) loses some. */
#define VENC_PIXEL_RATE 145e6
/* Above 60 fps that is no longer the limit: every frame costs a fixed time
 * whatever its size, and what is left of the frame period pays for pixels.
 * Measured at 120 fps (a period of 8.3 ms): 896x512 and a 768x432 crop lose
 * no frame, 1024x576 loses 7 to 12 of 1200, 1456x816 about 20; at 100 fps
 * 1536x864 loses 11 of 1000, at 90 fps 2 of 900, at 60 fps none. */
#define VENC_FRAME_OVERHEAD 6.2e-3 /* seconds */
#define VENC_PIXEL_RATE_NET 226e6
/* The widest picture the VPSS scales to. A wider scaled one comes out with
 * columns 1920 to 2047 as coloured stripes and the columns after them
 * displaced (seen at 2048, 2144 and 2256 wide, at 30 fps as at 56). A
 * picture that is only cropped, not scaled, is good at any width. */
#define VPSS_SCALED_WIDTH_MAX 1920
#define ANALYSIS_SIZE_MIN 32
#define VPSS_MAX_SCALE 32
/* The fastest rate the encoder's driver takes for its rate control; it
 * refuses a channel with more ("fr32DstFrameRate = 0x3D, not support"). */
#define VENC_FPS_MAX 60

enum { REC_H264 = 1, REC_ANALYSIS = 2, REC_INFO = 3, REC_END = 4 };

static int g_out = -1;
static int g_out_failed;

/* The pixels of a frame the encoder keeps up with at a frame rate. */
static double venc_frame_pixels(float fps)
{
	double by_rate = VENC_PIXEL_RATE / fps;
	double by_time = (1.0 / fps - VENC_FRAME_OVERHEAD) * VENC_PIXEL_RATE_NET;

	return by_time < by_rate ? by_time : by_rate;
}

static int video_plan(const struct opts *o)
{
	struct video *v = &g_vid;
	int x = 0, y = 0, w = g_mode->width, h = g_mode->height;

	memset(v, 0, sizeof(*v));
	if ((o->width > 0) != (o->height > 0)) {
		LOG("--width and --height go together\n");
		return -1;
	}
	v->fps = imx708_set_frame_rate(o->framerate);
	v->fps_clamped = o->framerate > imx708_max_fps() + 0.01f;
	if (v->fps_clamped)
		LOG("--framerate %g is more than this mode's %.2f fps: recording at %.2f\n",
		    o->framerate, imx708_max_fps(), v->fps);
	g_fps = v->fps;
	v->intra = o->intra > 0 ? o->intra : (int)(v->fps + 0.5f);

	if (o->have_roi) {
		x = (int)(o->roi[0] * g_mode->width + 0.5f) & ~1;
		y = (int)(o->roi[1] * g_mode->height + 0.5f) & ~1;
		w = (int)(o->roi[2] * g_mode->width + 0.5f);
		h = (int)(o->roi[3] * g_mode->height + 0.5f);
		if (w > g_mode->width - x)
			w = g_mode->width - x;
		if (h > g_mode->height - y)
			h = g_mode->height - y;
	}
	if (o->width > 0) {
		/* Scaled to the size asked for. */
		w &= ~1, h &= ~1;
		v->enc_w = o->width > g_mode->width ? g_mode->width : o->width;
		v->enc_h = o->height > g_mode->height ? g_mode->height : o->height;
		v->enc_w -= v->enc_w % VIDEO_SIZE_STEP;
		v->enc_h -= v->enc_h % VIDEO_SIZE_STEP;
		if ((v->enc_w != w || v->enc_h != h) && v->enc_w > VPSS_SCALED_WIDTH_MAX) {
			LOG("--width %d: a scaled picture is at most %d wide (crop with --roi "
			    "instead)\n", v->enc_w, VPSS_SCALED_WIDTH_MAX);
			return -1;
		}
		if ((double)v->enc_w * v->enc_h > venc_frame_pixels(v->fps))
			LOG("%dx%d at %.2f fps is more than the encoder keeps up with: expect "
			    "dropped frames\n", v->enc_w, v->enc_h, v->fps);
	} else {
		/* Encoded as cropped, without scaling: the crop gives up the few
		 * columns and rows the encoder's step does not take. */
		w -= w % VIDEO_SIZE_STEP, h -= h % VIDEO_SIZE_STEP;
		v->enc_w = w, v->enc_h = h;
		/* More than the encoder keeps up with at this rate: scaled down
		 * until it does, rather than frames lost. */
		if ((double)w * h > venc_frame_pixels(v->fps)) {
			double k = sqrt(venc_frame_pixels(v->fps) / ((double)w * h));

			if (w * k > VPSS_SCALED_WIDTH_MAX)
				k = (double)VPSS_SCALED_WIDTH_MAX / w;
			v->enc_w = (int)(w * k + 0.5), v->enc_h = (int)(h * k + 0.5);
			v->enc_w -= v->enc_w % VIDEO_SIZE_STEP;
			v->enc_h -= v->enc_h % VIDEO_SIZE_STEP;
			LOG("%dx%d at %.2f fps is more than the encoder keeps up with: scaled to %dx%d\n",
			    w, h, v->fps, v->enc_w, v->enc_h);
		}
	}
	if (w < VIDEO_SIZE_MIN || h < VIDEO_SIZE_MIN || v->enc_w < VIDEO_SIZE_MIN ||
	    v->enc_h < VIDEO_SIZE_MIN) {
		LOG("the video is smaller than %dx%d\n", VIDEO_SIZE_MIN, VIDEO_SIZE_MIN);
		return -1;
	}
	v->crop = (RECT_S){x, y, (CVI_U32)w, (CVI_U32)h};

	if (o->have_analysis) {
		int aw, ah;

		x = o->analysis[0] & ~1, y = o->analysis[1] & ~1;
		w = o->analysis[2], h = o->analysis[3];
		if (x < g_mode->width && w > g_mode->width - x)
			w = g_mode->width - x;
		if (y < g_mode->height && h > g_mode->height - y)
			h = g_mode->height - y;
		w &= ~1, h &= ~1;
		if (x >= g_mode->width || y >= g_mode->height || w < ANALYSIS_SIZE_MIN ||
		    h < ANALYSIS_SIZE_MIN) {
			LOG("--analysis: at least %dx%d pixels inside the %dx%d frame\n",
			    ANALYSIS_SIZE_MIN, ANALYSIS_SIZE_MIN, g_mode->width, g_mode->height);
			return -1;
		}
		/* Fit into --analysis-max keeping the shape; never enlarged. */
		aw = w, ah = h;
		if (aw > o->analysis_max[0])
			ah = (int)((double)ah * o->analysis_max[0] / aw + 0.5), aw = o->analysis_max[0];
		if (ah > o->analysis_max[1])
			aw = (int)((double)w * o->analysis_max[1] / h + 0.5), ah = o->analysis_max[1];
		if (aw < (w + VPSS_MAX_SCALE - 1) / VPSS_MAX_SCALE)
			aw = (w + VPSS_MAX_SCALE - 1) / VPSS_MAX_SCALE;
		if (ah < (h + VPSS_MAX_SCALE - 1) / VPSS_MAX_SCALE)
			ah = (h + VPSS_MAX_SCALE - 1) / VPSS_MAX_SCALE;
		aw = (aw + 1) & ~1, ah = (ah + 1) & ~1;
		if (aw < ANALYSIS_SIZE_MIN)
			aw = ANALYSIS_SIZE_MIN;
		if (ah < ANALYSIS_SIZE_MIN)
			ah = ANALYSIS_SIZE_MIN;
		v->an = (RECT_S){x, y, (CVI_U32)w, (CVI_U32)h};
		v->an_w = aw, v->an_h = ah;
	}
	return 0;
}

/* Buffers: the VI's full frames, the VPSS's pictures for the encoder and
 * the small analysis pictures, each in a pool of its own size. A picture
 * encoded at the frame's own size shares the VI's pool: of two pools with
 * the same block size only the first is used, and the VI then finds it
 * empty and loses frames (40 of 1000 at 1536x864 and 100 fps). */
static void video_vb_config(VB_CONFIG_S *vb)
{
	const struct video *v = &g_vid;
	CVI_U32 blk = COMMON_GetPicBufferSize(v->enc_w, v->enc_h, PIXEL_FORMAT_NV21,
					       DATA_BITWIDTH_8, COMPRESS_MODE_NONE, DEFAULT_ALIGN);
	int n = 1;

	vb->astCommPool[0].u32BlkCnt = 4;
	if (blk == vb->astCommPool[0].u32BlkSize) {
		vb->astCommPool[0].u32BlkCnt += VPSS_DEPTH + 2;
	} else {
		vb->astCommPool[n].u32BlkSize = blk;
		vb->astCommPool[n].u32BlkCnt = VPSS_DEPTH + 2;
		vb->astCommPool[n++].enRemapMode = VB_REMAP_MODE_CACHED;
	}
	if (v->an_w) {
		vb->astCommPool[n].u32BlkSize =
			COMMON_GetPicBufferSize(v->an_w, v->an_h, PIXEL_FORMAT_NV21, DATA_BITWIDTH_8,
						COMPRESS_MODE_NONE, DEFAULT_ALIGN);
		vb->astCommPool[n].u32BlkCnt = VPSS_DEPTH + 2;
		vb->astCommPool[n++].enRemapMode = VB_REMAP_MODE_CACHED;
	}
	vb->u32MaxPoolCnt = n;
}

static int vpss_chn_start(VPSS_CHN chn, int w, int h, const RECT_S *crop)
{
	VPSS_CHN_ATTR_S c;
	VPSS_CROP_INFO_S ci;

	memset(&c, 0, sizeof(c));
	c.u32Width = w;
	c.u32Height = h;
	c.enVideoFormat = VIDEO_FORMAT_LINEAR;
	c.enPixelFormat = PIXEL_FORMAT_NV21;
	c.stFrameRate.s32SrcFrameRate = -1;
	c.stFrameRate.s32DstFrameRate = -1;
	c.u32Depth = VPSS_DEPTH;
	c.stAspectRatio.enMode = ASPECT_RATIO_NONE;
	CHECK(CVI_VPSS_SetChnAttr(VPSS_GRP, chn, &c));
	memset(&ci, 0, sizeof(ci));
	ci.bEnable = CVI_TRUE;
	ci.enCropCoordinate = VPSS_CROP_ABS_COOR;
	ci.stCropRect = *crop;
	CHECK(CVI_VPSS_SetChnCrop(VPSS_GRP, chn, &ci));
	CHECK(CVI_VPSS_EnableChn(VPSS_GRP, chn));
	return 0;
}

/* The lowest H.264 level (as level_idc, ten times the level) whose limits
 * on the frame size and on macroblocks a second (table A-1 of the standard)
 * hold this video: 4.2 for 1536x864 at 60 fps, 5.1 at 120 fps. */
static int h264_level(int w, int h, float fps)
{
	static const struct {
		int idc;
		long frame_mbs, mbs_per_s;
	} levels[] = {
		{30, 1620, 40500},  {31, 3600, 108000},  {32, 5120, 216000},
		{40, 8192, 245760}, {42, 8704, 522240},  {50, 22080, 589824},
		{51, 36864, 983040}, {52, 36864, 2073600},
	};
	long mbs = (long)((w + 15) / 16) * ((h + 15) / 16);
	size_t i = 0;

	while (i < sizeof(levels) / sizeof(levels[0]) - 1 &&
	       (mbs > levels[i].frame_mbs || mbs * (double)fps > levels[i].mbs_per_s))
		i++;
	return levels[i].idc;
}

static int venc_h264_start(const struct opts *o)
{
	struct video *v = &g_vid;
	VENC_CHN_ATTR_S a;
	VENC_RECV_PIC_PARAM_S recv = {.s32RecvPicNum = -1};
	VENC_H264_VUI_S vui;
	VENC_H264_CBR_S *cbr = &a.stRcAttr.stH264Cbr;
	int kbps = o->bitrate / 1000;
	int fps = (int)(v->fps + 0.5f);

	/* Above the rate the driver takes, the encoder is told its fastest
	 * and a bit rate smaller by as much: it spends bits by the frame, so
	 * the stream then has the bit rate asked for. It encodes every frame
	 * it is sent whatever rate it was told. */
	if (fps > VENC_FPS_MAX) {
		kbps = (int)(kbps * (VENC_FPS_MAX / v->fps));
		fps = VENC_FPS_MAX;
	}
	v->level = h264_level(v->enc_w, v->enc_h, v->fps);
	memset(&a, 0, sizeof(a));
	a.stVencAttr.enType = PT_H264;
	a.stVencAttr.u32MaxPicWidth = v->enc_w;
	a.stVencAttr.u32MaxPicHeight = v->enc_h;
	a.stVencAttr.u32PicWidth = v->enc_w;
	a.stVencAttr.u32PicHeight = v->enc_h;
	a.stVencAttr.u32BufSize = 1024 * 1024;
	a.stVencAttr.u32Profile = 2; /* high */
	a.stVencAttr.bByFrame = CVI_TRUE;
	a.stVencAttr.bSingleCore = CVI_TRUE;
	a.stRcAttr.enRcMode = VENC_RC_MODE_H264CBR;
	cbr->u32Gop = v->intra;
	cbr->u32StatTime = 2;
	cbr->u32SrcFrameRate = fps;
	cbr->fr32DstFrameRate = fps;
	cbr->u32BitRate = kbps < 100 ? 100 : kbps;
	a.stGopAttr.enGopMode = VENC_GOPMODE_NORMALP;
	a.stGopAttr.stNormalP.s32IPQpDelta = 2;
	CHECK(CVI_VENC_CreateChn(VENC_CHN, &a));
	v->venc = 1;
	/* The stream's own timing, for players given the bare H.264. */
	if (CVI_VENC_GetH264Vui(VENC_CHN, &vui) == CVI_SUCCESS) {
		vui.stVuiTimeInfo.timing_info_present_flag = 1;
		vui.stVuiTimeInfo.fixed_frame_rate_flag = 1;
		vui.stVuiTimeInfo.num_units_in_tick = 1000;
		vui.stVuiTimeInfo.time_scale = (CVI_U32)(v->fps * 2000 + 0.5f);
		CVI_VENC_SetH264Vui(VENC_CHN, &vui);
	}
	CHECK(CVI_VENC_StartRecvFrame(VENC_CHN, &recv));
	v->recv = 1;
	return 0;
}

static const MMF_CHN_S g_vi_chn = {.enModId = CVI_ID_VI, .s32DevId = 0, .s32ChnId = CHN};
static const MMF_CHN_S g_vpss_grp = {.enModId = CVI_ID_VPSS, .s32DevId = VPSS_GRP, .s32ChnId = 0};

/* Before the ISP thread starts the sensor, like the VI channel: a channel
 * enabled once frames flow never receives one. */
static int video_start(const struct opts *o)
{
	struct video *v = &g_vid;
	VPSS_GRP_ATTR_S g;

	memset(&g, 0, sizeof(g));
	g.u32MaxW = g_mode->width;
	g.u32MaxH = g_mode->height;
	g.enPixelFormat = PIXEL_FORMAT_NV21;
	g.stFrameRate.s32SrcFrameRate = -1;
	g.stFrameRate.s32DstFrameRate = -1;
	CHECK(CVI_VPSS_CreateGrp(VPSS_GRP, &g));
	v->vpss = 1;
	CHECK(CVI_VPSS_ResetGrp(VPSS_GRP));
	if (vpss_chn_start(VPSS_VIDEO, v->enc_w, v->enc_h, &v->crop))
		return -1;
	v->chn0 = 1;
	if (v->an_w) {
		if (vpss_chn_start(VPSS_ANALYSIS, v->an_w, v->an_h, &v->an))
			return -1;
		v->chn1 = 1;
	}
	CHECK(CVI_VPSS_StartGrp(VPSS_GRP));
	CHECK(CVI_SYS_Bind(&g_vi_chn, &g_vpss_grp));
	v->bound = 1;
	return venc_h264_start(o);
}

/* The encoder first, then the VPSS, before the ISP and the VI go (the
 * order of the SDK's samples). */
static void video_stop(void)
{
	struct video *v = &g_vid;

	if (v->recv)
		CVI_VENC_StopRecvFrame(VENC_CHN);
	if (v->venc) {
		CVI_VENC_ResetChn(VENC_CHN);
		CVI_VENC_DestroyChn(VENC_CHN);
	}
	if (v->bound)
		CVI_SYS_UnBind(&g_vi_chn, &g_vpss_grp);
	if (v->chn1)
		CVI_VPSS_DisableChn(VPSS_GRP, VPSS_ANALYSIS);
	if (v->chn0)
		CVI_VPSS_DisableChn(VPSS_GRP, VPSS_VIDEO);
	if (v->vpss) {
		CVI_VPSS_StopGrp(VPSS_GRP);
		CVI_VPSS_DestroyGrp(VPSS_GRP);
	}
	v->recv = v->venc = v->bound = v->chn1 = v->chn0 = v->vpss = 0;
}

/* Writes all of it. Once a signal asked for the end, a reader that takes
 * nothing for a second is given up on, so the pipeline is still torn down. */
static int out_write(const void *buf, size_t len)
{
	const unsigned char *p = buf;

	if (g_out_failed)
		return -1;
	while (len) {
		ssize_t n;

		if (g_stop) {
			struct pollfd pfd = {.fd = g_out, .events = POLLOUT};
			int r = poll(&pfd, 1, 1000);

			if (r < 0 && errno == EINTR)
				continue;
			if (r <= 0) {
				if (r == 0)
					errno = ETIMEDOUT;
				goto fail;
			}
		}
		n = write(g_out, p, len);
		if (n < 0) {
			if (errno == EINTR)
				continue;
			goto fail;
		}
		p += n;
		len -= (size_t)n;
	}
	return 0;
fail:
	LOG("write %s\n", strerror(errno));
	g_out_failed = 1;
	return -1;
}

/* A record's 24-byte header (see the top of this file), little endian. */
static int put_header(int type, uint32_t seq, uint32_t len, uint64_t ts_us)
{
	unsigned char h[24] = {'T', 'V', 'R', '1', (unsigned char)type};

	for (int i = 0; i < 4; i++) {
		h[8 + i] = (unsigned char)(seq >> (8 * i));
		h[12 + i] = (unsigned char)(len >> (8 * i));
	}
	for (int i = 0; i < 8; i++)
		h[16 + i] = (unsigned char)(ts_us >> (8 * i));
	return out_write(h, sizeof(h));
}

static int put_json(int type, const char *json)
{
	uint32_t len = (uint32_t)strlen(json);

	return put_header(type, 0, len, 0) || out_write(json, len);
}

/* The encoder writes the level that fits the rate it was told, which is
 * not the real one above VENC_FPS_MAX (and it picks 4.2 for less, too): a
 * sequence parameter set with a lower level than the video needs gets the
 * needed one. level_idc is the fourth byte of the SPS, after the NAL
 * header, profile_idc and the constraint flags, all of fixed length. */
static void raise_level(CVI_U8 *p, CVI_U32 len)
{
	CVI_U32 i = 0;

	while (i < len && i < 4 && p[i] == 0)
		i++;
	if (i < 2 || i + 4 >= len || p[i] != 1 || (p[i + 1] & 0x1f) != 7)
		return;
	if (p[i + 4] < g_vid.level)
		p[i + 4] = (CVI_U8)g_vid.level;
}

/* One encoded frame: its packets (SPS, PPS, slice) as one access unit. */
static int put_stream(const VENC_STREAM_S *st, uint32_t seq, uint64_t ts_us)
{
	uint32_t len = 0;

	for (CVI_U32 i = 0; i < st->u32PackCount; i++)
		len += st->pstPack[i].u32Len - st->pstPack[i].u32Offset;
	if (put_header(REC_H264, seq, len, ts_us))
		return -1;
	for (CVI_U32 i = 0; i < st->u32PackCount; i++) {
		const VENC_PACK_S *p = &st->pstPack[i];

		raise_level(p->pu8Addr + p->u32Offset, p->u32Len - p->u32Offset);
		if (out_write(p->pu8Addr + p->u32Offset, p->u32Len - p->u32Offset))
			return -1;
	}
	return 0;
}

/* An analysis frame: width, height, then the luma plane without padding.
 * `buf` holds `size` bytes, 4 + width * height for the channel's size. */
static int put_analysis(const VIDEO_FRAME_INFO_S *f, unsigned char *buf, size_t size)
{
	const VIDEO_FRAME_S *v = &f->stVFrame;
	uint32_t w = v->u32Width, h = v->u32Height, stride = v->u32Stride[0];
	CVI_U8 *y;

	/* A frame of another size than the channel's is not copied: it would
	 * run past `buf` or past the luma plane. */
	if (!w || !h || w > 0xffff || h > 0xffff || (size_t)w * h > size - 4 || stride < w ||
	    (size_t)(h - 1) * stride + w > v->u32Length[0])
		return -1;
	y = CVI_SYS_MmapCache(v->u64PhyAddr[0], v->u32Length[0]);
	if (!y)
		return -1;
	CVI_SYS_IonInvalidateCache(v->u64PhyAddr[0], y, v->u32Length[0]);
	buf[0] = (unsigned char)w, buf[1] = (unsigned char)(w >> 8);
	buf[2] = (unsigned char)h, buf[3] = (unsigned char)(h >> 8);
	for (uint32_t r = 0; r < h; r++)
		memcpy(buf + 4 + (size_t)r * w, y + (size_t)r * stride, w);
	CVI_SYS_Munmap(y, v->u32Length[0]);
	return put_header(REC_ANALYSIS, v->u32TimeRef, 4 + w * h, v->u64PTS) ||
	       out_write(buf, 4 + (size_t)w * h);
}

/* --full-exposure: the exposure stays at the longest the frame allows (the
 * frame less the sensor's margin) and AE works with the gain alone. */
static int full_exposure(const struct opts *o, const struct imx708_timing *t)
{
	ISP_EXPOSURE_ATTR_S e;
	CVI_U32 us = (CVI_U32)ceil((t->frame_lines - t->margin_lines) * t->line_us) + 2;

	/* As a range of one value for the automatic exposure: its manual
	 * mode stops at 100 ms. --gain narrows the gain the same way. */
	CHECK(CVI_ISP_GetExposureAttr(PIPE, &e));
	e.enOpType = OP_TYPE_AUTO;
	e.stAuto.stExpTimeRange.u32Min = us;
	e.stAuto.stExpTimeRange.u32Max = us;
	if (o->gain > 0) {
		CVI_U32 g = (CVI_U32)(o->gain * 1024 + 0.5f);

		e.stAuto.stAGainRange.u32Min = e.stAuto.stAGainRange.u32Max = g < 1024 ? 1024 : g;
		e.stAuto.stDGainRange.u32Min = e.stAuto.stDGainRange.u32Max = 1024;
		e.stAuto.stISPDGainRange.u32Min = e.stAuto.stISPDGainRange.u32Max = 1024;
	}
	CHECK(CVI_ISP_SetExposureAttr(PIPE, &e));
	return 0;
}

static int record(const struct opts *o)
{
	struct video *v = &g_vid;
	struct opts eo = *o;
	struct imx708_timing t;
	ISP_EXP_INFO_S ei;
	VIDEO_FRAME_INFO_S vf, af;
	VENC_STREAM_S stream;
	VENC_PACK_S *packs = NULL;
	CVI_U32 npacks = 0;
	unsigned char *abuf = NULL;
	char json[640], an[96] = "null";
	uint64_t first_pts = 0, last_pts = 0, limit_us;
	uint32_t last_seq = 0;
	unsigned frames = 0, dropped = 0, enc_errors = 0, an_frames = 0;
	double period_us;
	/* How long to wait for a frame before the camera counts as stopped. */
	int frame_ms = 1000 + (int)(2000 / v->fps);
	int ret = -1, n;
	struct sched_param sp = {.sched_priority = 40};

	/* Above the ordinary processes of this one-core board (the reader of
	 * this stream among them), below the ISP thread: a frame not taken in
	 * time is a frame lost. The loop sleeps until the next frame. */
	sched_setscheduler(0, SCHED_RR, &sp);

	if (!strcmp(o->output, "-")) {
		g_out = fileno(g_stdout);
		/* Room in the pipe (64 kB by default) for a reader that is busy
		 * for a moment: a second or so of records. Not a pipe, no harm. */
		if (fcntl(g_out, F_SETPIPE_SZ, 4 << 20) < 0)
			fcntl(g_out, F_SETPIPE_SZ, 1 << 20);
	} else {
		g_out = open(o->output, O_WRONLY | O_CREAT | O_TRUNC, 0644);
		if (g_out < 0) {
			LOG("%s: %s\n", o->output, strerror(errno));
			return -1;
		}
	}
	if (v->an_w) {
		abuf = malloc(4 + (size_t)v->an_w * v->an_h);
		if (!abuf)
			return -1;
	}
	/* --shutter gives way to --full-exposure. */
	if (o->full_exposure)
		eo.shutter_us = 0, eo.gain = 0;
	if (lock_exposure(&eo))
		goto out;
	/* The VI passes nothing on for its first 30 frames, whatever the rate. */
	if (CVI_VPSS_GetChnFrame(VPSS_GRP, VPSS_VIDEO, &vf, 4000 + (int)(32000 / v->fps)) !=
	    CVI_SUCCESS) {
		if (g_stop)
			LOG("stopped by a signal\n");
		else
			LOG("no frame from the camera (MIPI lanes %d,%d,%d?)\n", o->lanes[0],
			    o->lanes[1], o->lanes[2]);
		goto out;
	}
	if (vcm_open(o->i2c_bus, imx708_module_id()) == 0)
		vcm_set_code(vcm_code_for(o->have_lens_position ? o->lens_position :
								   VCM_DEFAULT_DIOPTRES));
	/* The ISP's first frame or two are black: not part of the recording. */
	for (int i = 0; i < VIDEO_SKIP_FRAMES; i++) {
		CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_VIDEO, &vf);
		if (CVI_VPSS_GetChnFrame(VPSS_GRP, VPSS_VIDEO, &vf, frame_ms) != CVI_SUCCESS) {
			LOG("the camera stopped sending frames\n");
			goto out;
		}
	}
	if (imx708_get_timing(PIPE, &t)) {
		LOG("cannot read the sensor's timing\n");
		goto release;
	}
	if (o->full_exposure) {
		if (full_exposure(o, &t))
			goto release;
		/* The frames until the sensor has the new exposure are not part
		 * of the recording. */
		for (int i = 0; !g_stop; i++) {
			if (imx708_get_timing(PIPE, &t) == 0 &&
			    t.exposure_lines + t.margin_lines >= t.frame_lines)
				break;
			if (i == 60) {
				LOG("--full-exposure: the exposure stays at %.0f us of %.0f\n",
				    t.exposure_lines * t.line_us, t.frame_lines * t.line_us);
				break;
			}
			CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_VIDEO, &vf);
			if (CVI_VPSS_GetChnFrame(VPSS_GRP, VPSS_VIDEO, &vf, frame_ms) != CVI_SUCCESS) {
				LOG("the camera stopped sending frames\n");
				goto out;
			}
		}
	}
	period_us = t.frame_lines * t.line_us;
	memset(&ei, 0, sizeof(ei));
	CVI_ISP_QueryExposureInfo(PIPE, &ei);
	if (v->an_w)
		snprintf(an, sizeof(an), "[%d,%d,%u,%u,%d,%d]", v->an.s32X, v->an.s32Y, v->an.u32Width,
			 v->an.u32Height, v->an_w, v->an_h);
	n = snprintf(json, sizeof(json),
		     "{\"mode\":\"%dx%d\",\"origin\":[%u,%u],\"width\":%d,\"height\":%d,\"fps\":%.3f,"
		     "\"frame_period_us\":%.0f,\"exposure_us\":%.0f,\"full_exposure\":%s,"
		     "\"roi\":[%d,%d,%u,%u],\"analysis\":%s,\"max_fps\":%.3f,"
		     "\"requested_fps\":%.3f,\"fps_clamped\":%s,\"exposure_margin_us\":%.0f,"
		     "\"frame_lines\":%u,\"exposure_lines\":%u,\"gain\":%.3f,\"bitrate\":%d,"
		     "\"intra\":%d}",
		     g_mode->width, g_mode->height, g_mode->crop_x / 2, g_mode->crop_y / 2, v->enc_w,
		     v->enc_h, 1e6 / period_us, period_us,
		     t.exposure_lines * t.line_us, o->full_exposure ? "true" : "false", v->crop.s32X,
		     v->crop.s32Y, v->crop.u32Width, v->crop.u32Height, an, imx708_max_fps(),
		     o->framerate, v->fps_clamped ? "true" : "false", t.margin_lines * t.line_us,
		     t.frame_lines, t.exposure_lines, ei.u32AGain / 1024.0 * (ei.u32ISPDGain ?
		     ei.u32ISPDGain / 1024.0 : 1), o->bitrate, v->intra);
	if (n < 0 || n >= (int)sizeof(json) || put_json(REC_INFO, json))
		goto release;

	/* --timeout counts from the first frame delivered, on the frames' own
	 * clock: 10 s at 30 fps are 300 frames. */
	first_pts = vf.stVFrame.u64PTS;
	limit_us = (uint64_t)o->timeout_ms * 1000;
	limit_us = limit_us > period_us / 2 ? limit_us - (uint64_t)(period_us / 2) : 0;
	ret = 0;
	for (;;) {
		uint32_t seq = vf.stVFrame.u32TimeRef;
		uint64_t pts = vf.stVFrame.u64PTS;
		VENC_CHN_STATUS_S status;
		CVI_S32 sent;
		int caught_up;

		if (o->verbose && frames < 5)
			LOG("frame %u: counter %u, pts %llu\n", frames, seq, (unsigned long long)pts);
		if (frames && seq > last_seq + 1)
			dropped += seq - last_seq - 1;
		last_seq = seq;
		last_pts = pts;
		sent = CVI_VENC_SendFrame(VENC_CHN, &vf, 2000);
		/* The analysis picture of the same VI frame, while the encoder
		 * works. Older ones (from before the first frame, or whose video
		 * frame was lost) go out too, each under its own number, except
		 * those from before the recording. */
		while (v->an_w) {
			if (CVI_VPSS_GetChnFrame(VPSS_GRP, VPSS_ANALYSIS, &af, 200) != CVI_SUCCESS)
				break;
			if (af.stVFrame.u64PTS < first_pts) {
				CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_ANALYSIS, &af);
				continue;
			}
			if (o->verbose && frames < 5)
				LOG("analysis %u: counter %u, pts %llu, %ux%u stride %u\n", frames,
				    af.stVFrame.u32TimeRef, (unsigned long long)af.stVFrame.u64PTS,
				    af.stVFrame.u32Width, af.stVFrame.u32Height,
				    af.stVFrame.u32Stride[0]);
			if (put_analysis(&af, abuf, 4 + (size_t)v->an_w * v->an_h) == 0)
				an_frames++;
			caught_up = af.stVFrame.u64PTS >= pts;
			CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_ANALYSIS, &af);
			if (caught_up)
				break;
		}
		if (sent != CVI_SUCCESS) {
			enc_errors++;
		} else {
			if (CVI_VENC_QueryStatus(VENC_CHN, &status) != CVI_SUCCESS || !status.u32CurPacks)
				status.u32CurPacks = 8;
			if (status.u32CurPacks > npacks) {
				VENC_PACK_S *p = realloc(packs, status.u32CurPacks * sizeof(*p));

				if (!p) {
					ret = -1;
					break;
				}
				packs = p;
				npacks = status.u32CurPacks;
			}
			memset(&stream, 0, sizeof(stream));
			memset(packs, 0, npacks * sizeof(*packs));
			stream.pstPack = packs;
			if (CVI_VENC_GetStream(VENC_CHN, &stream, 2000) != CVI_SUCCESS) {
				enc_errors++;
			} else {
				put_stream(&stream, seq, pts);
				CVI_VENC_ReleaseStream(VENC_CHN, &stream);
			}
		}
		CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_VIDEO, &vf);
		frames++;
		if (g_out_failed) {
			ret = -1;
			goto out;
		}
		if (g_stop)
			goto out;
		if (CVI_VPSS_GetChnFrame(VPSS_GRP, VPSS_VIDEO, &vf, frame_ms) != CVI_SUCCESS) {
			if (!g_stop) {
				LOG("the camera stopped sending frames\n");
				ret = -1;
			}
			goto out;
		}
		if (vf.stVFrame.u64PTS - first_pts >= limit_us)
			break;
	}
release:
	CVI_VPSS_ReleaseChnFrame(VPSS_GRP, VPSS_VIDEO, &vf);
out:
	/* The end record goes out however the recording ended, if any frame
	 * did: it is how the reader knows the stream is complete. */
	if (frames) {
		snprintf(json, sizeof(json),
			 "{\"frames\":%u,\"dropped\":%u,\"encoder_errors\":%u,\"elapsed_ms\":%.0f,"
			 "\"analysis_frames\":%u,\"stopped\":%s}",
			 frames, dropped, enc_errors, (last_pts - first_pts + period_us) / 1000,
			 an_frames, g_stop ? "true" : "false");
		if (put_json(REC_END, json))
			ret = -1;
		if (o->verbose)
			LOG("%s\n", json);
	}
	if (g_out != fileno(g_stdout) && close(g_out) != 0)
		ret = -1;
	free(packs);
	free(abuf);
	return ret;
}

/* ---------------------------------------------------------------- main */

/* With CVI_STILL_DEBUG set and no IMX708 found: which addresses answer on
 * the camera's bus while it is powered (a GC4653 module sits at 0x29). */
static void scan_bus(int bus)
{
	char dev[16];
	int fd;

	snprintf(dev, sizeof(dev), "/dev/i2c-%d", bus);
	fd = open(dev, O_RDWR);
	if (fd < 0)
		return;
	LOG("devices on %s:", dev);
	for (int a = 0x03; a < 0x78; a++) {
		unsigned char b;

		if (ioctl(fd, I2C_SLAVE_FORCE, a) == 0 && read(fd, &b, 1) == 1)
			fprintf(stderr, " 0x%02x", a);
	}
	fprintf(stderr, "\n");
	close(fd);
}

static int list_cameras(const struct opts *o)
{
	/* The probe needs the module powered: bring up just enough. */
	if (sys_init(o) || sensor_start(o) || vi_dev_start() || mipi_start())
		return 1;
	if (stSnsImx708_Obj.pfnSnsProbe(PIPE) != CVI_SUCCESS) {
		if (getenv("CVI_STILL_DEBUG"))
			scan_bus(o->i2c_bus);
		fprintf(g_stdout, "No cameras available!\n");
		return 0;
	}
	fprintf(g_stdout, "Available cameras\n-----------------\n");
	fprintf(g_stdout, "0 : %s [%dx%d 10-bit RGGB] (cvi i2c-%d 0x1a)\n", imx708_model_name(),
	       g_mode->width, g_mode->height, o->i2c_bus);
	fprintf(g_stdout, "    Modes: 'SRGGB10' : %dx%d [30.00 fps - (%u, %u)/%ux%u crop]\n",
		g_mode->width, g_mode->height, g_mode->crop_x, g_mode->crop_y, g_mode->crop_w,
		g_mode->crop_h);
	return 0;
}

static void on_signal(int sig)
{
	(void)sig;
	g_stop = 1;
}

int main(int argc, char **argv)
{
	struct opts o;
	int ret;

	if (parse_args(argc, argv, &o))
		return 2;
	{
		int fd = dup(STDOUT_FILENO);

		g_stdout = fd >= 0 ? fdopen(fd, "wb") : NULL;
		if (!g_stdout || dup2(STDERR_FILENO, STDOUT_FILENO) < 0) {
			LOG("cannot set up stdout: %s\n", strerror(errno));
			return 1;
		}
	}
	{
		struct sigaction sa;

		memset(&sa, 0, sizeof(sa));
		sa.sa_handler = on_signal;
		sigaction(SIGINT, &sa, NULL);
		sigaction(SIGTERM, &sa, NULL);
		/* A closed reader is a write error, not a sudden death. */
		signal(SIGPIPE, SIG_IGN);
	}
	if (o.list_cameras) {
		ret = list_cameras(&o);
		fflush(g_stdout);
		pipeline_stop();
		return ret;
	}
	if (imx708_load_regs(o.regs))
		return 1;
	if (o.video && video_plan(&o))
		return 2;
	if (pipeline_start(&o)) {
		pipeline_stop();
		return 1;
	}
	ret = o.video ? record(&o) : capture(&o);
	vcm_close();
	pipeline_stop();
	return ret ? 1 : 0;
}
