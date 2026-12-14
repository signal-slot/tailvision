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
 * The frame is always the sensor's 2x2 binned 2304x1296; --width/--height
 * are accepted and ignored (tailvision reads the size from the JPEG).
 */
#include <errno.h>
#include <fcntl.h>
#include <getopt.h>
#include <math.h>
#include <pthread.h>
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

#include "cvi_ae.h"
#include "cvi_awb.h"
#include "cvi_buffer.h"
#include "cvi_isp.h"
#include "cvi_mipi.h"
#include "cvi_sys.h"
#include "cvi_vb.h"
#include "cvi_venc.h"
#include "cvi_vi.h"

#include "imx708.h"
#include "vcm.h"

#define PIPE 0
#define DEV 0
#define CHN 0
#define VENC_CHN 0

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
};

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
		"                 [--regs FILE] [--verbose] [--af-window X,Y,W,H (fractions)]\n");
}

enum {
	O_LIST = 256, O_NOPREVIEW, O_ENCODING, O_TIMEOUT, O_QUALITY, O_WIDTH, O_HEIGHT,
	O_SHUTTER, O_GAIN, O_AWBGAINS, O_AFMODE, O_LENSPOS, O_AFCAPTURE, O_METADATA,
	O_METAFMT, O_HFLIP, O_VFLIP, O_I2CBUS, O_LANES, O_PNSWAP, O_MCLK, O_REGS, O_VERBOSE, O_AFWIN,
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
		{0, 0, 0, 0},
	};
	int c, v[5];

	memset(o, 0, sizeof(*o));
	o->output = "-";
	o->timeout_ms = 1500;
	o->quality = 93;
	o->i2c_bus = 4;
	o->regs = IMX708_REGS_PATH;
	o->lanes[0] = 2, o->lanes[1] = 4, o->lanes[2] = 3, o->lanes[3] = -1, o->lanes[4] = -1;
	while ((c = getopt_long(argc, argv, "o:t:q:n", long_opts, NULL)) != -1) {
		switch (c) {
		case O_LIST:
			o->list_cameras = 1;
			break;
		case O_NOPREVIEW:
		case 'n':
		case O_WIDTH:
		case O_HEIGHT:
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

static int sys_init(void)
{
	VB_CONFIG_S vb;
	CVI_U32 blk = COMMON_GetPicBufferSize(IMX708_WIDTH, IMX708_HEIGHT, PIXEL_FORMAT_NV21,
					       DATA_BITWIDTH_8, COMPRESS_MODE_NONE, DEFAULT_ALIGN);

	CVI_SYS_Exit();
	CVI_VB_Exit();
	memset(&vb, 0, sizeof(vb));
	vb.u32MaxPoolCnt = 1;
	vb.astCommPool[0].u32BlkSize = blk;
	vb.astCommPool[0].u32BlkCnt = 3;
	vb.astCommPool[0].enRemapMode = VB_REMAP_MODE_CACHED;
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
		.u16Width = IMX708_WIDTH, .u16Height = IMX708_HEIGHT, .f32Fps = 30};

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
	a.stSynCfg.stTimingBlank.u32HsyncAct = IMX708_WIDTH;
	a.stSynCfg.stTimingBlank.u32VsyncVact = IMX708_HEIGHT;
	a.enInputDataType = VI_DATA_TYPE_RGB;
	a.stSize.u32Width = IMX708_WIDTH;
	a.stSize.u32Height = IMX708_HEIGHT;
	a.stWDRAttr.enWDRMode = WDR_MODE_NONE;
	a.stWDRAttr.u32CacheLine = IMX708_HEIGHT;
	a.enBayerFormat = BAYER_FORMAT_RG;
	a.snrFps = 30;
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
	p.u32MaxW = IMX708_WIDTH;
	p.u32MaxH = IMX708_HEIGHT;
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
	pub.stWndRect.u32Width = IMX708_WIDTH;
	pub.stWndRect.u32Height = IMX708_HEIGHT;
	pub.stSnsSize.u32Width = IMX708_WIDTH;
	pub.stSnsSize.u32Height = IMX708_HEIGHT;
	pub.f32FrameRate = 30;
	pub.enBayer = BAYER_RGGB;
	pub.enWDRMode = WDR_MODE_NONE;
	CHECK(CVI_ISP_SetPubAttr(PIPE, &pub));

	memset(&st, 0, sizeof(st));
	CVI_ISP_GetStatisticsConfig(PIPE, &st);
	st.stAECfg.stCrop[0].bEnable = 0;
	st.stAECfg.stCrop[0].u16W = IMX708_WIDTH;
	st.stAECfg.stCrop[0].u16H = IMX708_HEIGHT;
	memset(st.stAECfg.au8Weight, 1, sizeof(st.stAECfg.au8Weight));
	st.stWBCfg.u16ZoneRow = AWB_ZONE_ORIG_ROW;
	st.stWBCfg.u16ZoneCol = AWB_ZONE_ORIG_COLUMN;
	st.stWBCfg.stCrop.bEnable = 0;
	st.stWBCfg.stCrop.u16W = IMX708_WIDTH;
	st.stWBCfg.stCrop.u16H = IMX708_HEIGHT;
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
	c.stSize.u32Width = IMX708_WIDTH;
	c.stSize.u32Height = IMX708_HEIGHT;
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
	if (sys_init() || sensor_start(o) || vi_dev_start() || mipi_start())
		return -1;
	if (stSnsImx708_Obj.pfnSnsProbe(PIPE) != CVI_SUCCESS)
		return -1;
	if (vi_pipe_start() || isp_start() || vi_chn_start(o) || isp_run())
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
	fprintf(f, "    \"ScalerCrop\": \"(0, 0)/4608x2592\",\n");
	fprintf(f, "    \"SensorMode\": \"%dx%d binned\",\n", IMX708_WIDTH, IMX708_HEIGHT);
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
	if (sys_init() || sensor_start(o) || vi_dev_start() || mipi_start())
		return 1;
	if (stSnsImx708_Obj.pfnSnsProbe(PIPE) != CVI_SUCCESS) {
		if (getenv("CVI_STILL_DEBUG"))
			scan_bus(o->i2c_bus);
		fprintf(g_stdout, "No cameras available!\n");
		return 0;
	}
	fprintf(g_stdout, "Available cameras\n-----------------\n");
	fprintf(g_stdout, "0 : %s [%dx%d 10-bit RGGB] (cvi i2c-%d 0x1a)\n", imx708_model_name(),
	       IMX708_WIDTH, IMX708_HEIGHT, o->i2c_bus);
	fprintf(g_stdout, "    Modes: 'SRGGB10' : %dx%d [30.00 fps - (0, 0)/4608x2592 crop]\n", IMX708_WIDTH,
	       IMX708_HEIGHT);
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
	if (pipeline_start(&o)) {
		pipeline_stop();
		return 1;
	}
	ret = capture(&o);
	vcm_close();
	pipeline_stop();
	return ret ? 1 : 0;
}
