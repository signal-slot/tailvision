// SPDX-License-Identifier: MIT
/*
 * Sony IMX708 (Raspberry Pi Camera Module 3 and 3 Wide) as a sensor object
 * for the SOPHGO SG2002 ISP (cvitek middleware, ISP_SNS_OBJ_S).
 *
 * Two modes, both 2x2 binned, RAW10 over two MIPI lanes at 450 MHz
 * (imx708_set_mode(), see g_modes below): the whole sensor as 2304x1296,
 * which is the default, and its central two thirds as 1536x864, whose
 * shorter lines and frame reach 120 fps. Either runs at 30 fps unless
 * imx708_set_frame_rate() shortens the frame (less vertical blanking of the
 * same mode), for video.
 * The start-up register settings are not in this file:
 * imx708_load_regs() reads them at run time from imx708.regs (GPL-2.0,
 * from Raspberry Pi's Linux driver; see there).
 *
 * The ISP's auto exposure drives the sensor through the callbacks below:
 * exposure in lines (0x0202), analogue gain as the sensor's code
 * gain = 1024 / (1024 - code) (0x0204), frame length in lines (0x0340).
 * The ISP writes those registers itself, in sync with the frame, from the
 * list cmos_get_sns_regs_info() hands it.
 */
#include <ctype.h>
#include <errno.h>
#include <stdint.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <linux/i2c-dev.h>
#include <linux/i2c.h>

#include <linux/cvi_comm_video.h>
#include <linux/cvi_type.h>
#include <linux/vi_snsr.h>

#include "cvi_ae.h"
#include "cvi_ae_comm.h"
#include "cvi_awb.h"
#include "cvi_awb_comm.h"
#include "cvi_comm_sns.h"
#include "cvi_isp.h"
#include "cvi_sns_ctrl.h"

#include "imx708.h"

#define IMX708_ID 708
#define IMX708_I2C_ADDR 0x1a

#define REG_MODE_SELECT 0x0100
#define REG_ORIENTATION 0x0101
#define REG_MODULE_ID 0x0000
#define REG_CHIP_ID 0x0016
#define REG_FRAME_LENGTH 0x0340
#define REG_EXPOSURE 0x0202
#define REG_ANALOG_GAIN 0x0204
#define REG_DIGITAL_GAIN 0x020e
#define REG_PDAF_GAINS_L 0x7b10
#define REG_LPF_INTENSITY_EN 0xc428

#define REG_LINE_LENGTH 0x0342
#define REG_X_OUT_SIZE 0x034c
#define REG_Y_OUT_SIZE 0x034e

/* The modes: what the ISP and the timing arithmetic need to know of each.
 * The register writes that put the sensor into one are in imx708.regs, in
 * the section named here. A frame is the mode's lines and at least
 * MIN_BLANK_LINES of blanking, so the fastest rates are
 * 585.6 MHz / 7824 / 1336 = 56.02 fps and 566.4 MHz / 5216 / 904 = 120.12. */
static const struct imx708_mode g_modes[] = {
	{.name = "wide", .section = "mode_2x2binned", .width = 2304, .height = 1296,
	 .line_length = 7824, .pixel_rate = 585600000,
	 .crop_x = 0, .crop_y = 0, .crop_w = 4608, .crop_h = 2592},
	{.name = "fast", .section = "mode_2x2binned_720p", .width = 1536, .height = 864,
	 .line_length = 5216, .pixel_rate = 566400000,
	 .crop_x = 768, .crop_y = 432, .crop_w = 3072, .crop_h = 1728},
};
#define NUM_MODES (sizeof(g_modes) / sizeof(g_modes[0]))
static const struct imx708_mode *g_mode = &g_modes[0];

#define MIN_BLANK_LINES 40u
#define FPS_STD 30.0f
#define FRAME_LINES_MAX 0xffffu
#define EXPOSURE_OFFSET 48u
#define EXPOSURE_MIN 4u
#define AGAIN_CODE_MIN 112u
#define AGAIN_CODE_MAX 960u

/* The registers the ISP rewrites every frame, in this order. */
enum {
	R_EXP_H,
	R_EXP_L,
	R_AGAIN_H,
	R_AGAIN_L,
	R_FL_H,
	R_FL_L,
	R_NUM
};

static ISP_SNS_STATE_S *g_state[VI_MAX_PIPE_NUM];
static ISP_SNS_COMMBUS_U g_bus[VI_MAX_PIPE_NUM] = {
	[0] = {.s8I2cDev = 4},
	[1 ... VI_MAX_PIPE_NUM - 1] = {.s8I2cDev = -1},
};
static int g_fd[VI_MAX_PIPE_NUM] = {[0 ... VI_MAX_PIPE_NUM - 1] = -1};
static CVI_U8 g_addr = IMX708_I2C_ADDR;
static CVI_U32 g_init_exposure[VI_MAX_PIPE_NUM];
static CVI_U32 g_lines_per_500ms[VI_MAX_PIPE_NUM];
static ISP_SNS_MIRRORFLIP_TYPE_E g_mirror_flip[VI_MAX_PIPE_NUM];
static CVI_U16 g_module_id;
/* The frame rate the sensor starts at and its frame length in lines. AE
 * may lengthen the frame (slower) from there unless the rate is fixed. */
static CVI_FLOAT g_fps = FPS_STD;
static CVI_U32 g_frame_lines;
static int g_fps_fixed;

static double line_rate(void)
{
	return (double)g_mode->pixel_rate / g_mode->line_length;
}

static CVI_U32 frame_lines_min(void)
{
	return (CVI_U32)g_mode->height + MIN_BLANK_LINES;
}

/* Lines per frame at FPS_STD, rounded down: 2494 for the 2304x1296 mode. */
static CVI_U32 frame_lines_std(void)
{
	return (CVI_U32)(line_rate() / FPS_STD);
}

static CVI_U32 frame_lines(void)
{
	return g_frame_lines ? g_frame_lines : frame_lines_std();
}

static struct combo_dev_attr_s g_rx_attr = {
	.input_mode = INPUT_MODE_MIPI,
	.mac_clk = RX_MAC_CLK_400M,
	.mipi_attr = {
		.raw_data_type = RAW_DATA_10BIT,
		/* clock, data 0, data 1: the Pi camera cable on the LicheeRV Nano */
		.lane_id = {2, 4, 3, -1, -1},
		.pn_swap = {0, 0, 0, 0, 0},
		.wdr_mode = CVI_MIPI_WDR_MODE_NONE,
		.dphy = {
			.enable = 1,
			.hs_settle = 8,
		},
	},
	/* The camera module has its own 24 MHz oscillator. */
	.mclk = {
		.cam = 0,
		.freq = CAMPLL_FREQ_NONE,
	},
	.devno = 0,
};

/* ---------------------------------------------------------------- I2C */

static int i2c_open(VI_PIPE pipe)
{
	char dev[16];

	if (g_fd[pipe] >= 0)
		return 0;
	snprintf(dev, sizeof(dev), "/dev/i2c-%d", g_bus[pipe].s8I2cDev);
	g_fd[pipe] = open(dev, O_RDWR);
	if (g_fd[pipe] < 0) {
		fprintf(stderr, "imx708: open %s: %s\n", dev, strerror(errno));
		return -1;
	}
	if (ioctl(g_fd[pipe], I2C_SLAVE_FORCE, g_addr) < 0) {
		fprintf(stderr, "imx708: I2C_SLAVE_FORCE 0x%02x: %s\n", g_addr, strerror(errno));
		close(g_fd[pipe]);
		g_fd[pipe] = -1;
		return -1;
	}
	return 0;
}

static void i2c_close(VI_PIPE pipe)
{
	if (g_fd[pipe] >= 0) {
		close(g_fd[pipe]);
		g_fd[pipe] = -1;
	}
}

int imx708_write_register(VI_PIPE pipe, int addr, int data)
{
	CVI_U8 buf[3] = {(CVI_U8)(addr >> 8), (CVI_U8)addr, (CVI_U8)data};

	if (g_fd[pipe] < 0)
		return CVI_FAILURE;
	if (write(g_fd[pipe], buf, sizeof(buf)) != (ssize_t)sizeof(buf)) {
		fprintf(stderr, "imx708: write 0x%04x: %s\n", addr, strerror(errno));
		return CVI_FAILURE;
	}
	return CVI_SUCCESS;
}

int imx708_read_register(VI_PIPE pipe, int addr)
{
	CVI_U8 a[2] = {(CVI_U8)(addr >> 8), (CVI_U8)addr};
	CVI_U8 v = 0;

	if (g_fd[pipe] < 0)
		return -1;
	if (write(g_fd[pipe], a, sizeof(a)) != (ssize_t)sizeof(a) || read(g_fd[pipe], &v, 1) != 1)
		return -1;
	return v;
}

static int read16(VI_PIPE pipe, int addr)
{
	int h = imx708_read_register(pipe, addr);
	int l = imx708_read_register(pipe, addr + 1);

	return (h < 0 || l < 0) ? -1 : (h << 8) | l;
}

/* ------------------------------------------------- register settings */

enum { SEC_COMMON, SEC_PDAF, SEC_LINK, SEC_MODE0, SEC_NUM = SEC_MODE0 + NUM_MODES };

/* The mode sections are named by g_modes. */
static const char *section_name(int sec)
{
	static const char *const fixed[SEC_MODE0] = {"common", "pdaf", "link_450mhz"};

	return sec < SEC_MODE0 ? fixed[sec] : g_modes[sec - SEC_MODE0].section;
}

static int mode_section(void)
{
	return SEC_MODE0 + (int)(g_mode - g_modes);
}

struct reg_write {
	uint16_t addr;
	uint8_t val;
};

static struct reg_write *g_regs[SEC_NUM];
static size_t g_nregs[SEC_NUM];
static int g_write_errors;

static void free_regs(void)
{
	for (int i = 0; i < SEC_NUM; i++) {
		free(g_regs[i]);
		g_regs[i] = NULL;
		g_nregs[i] = 0;
	}
}

/* Only blanks or a comment left on the line. */
static int at_line_end(const char *p)
{
	p += strspn(p, " \t\r\n");
	return *p == '\0' || *p == '#';
}

/* The last value a section writes to a 16-bit register, or -1. */
static int section_reg16(int sec, unsigned addr)
{
	int h = -1, l = -1;

	for (size_t i = 0; i < g_nregs[sec]; i++) {
		if (g_regs[sec][i].addr == addr)
			h = g_regs[sec][i].val;
		if (g_regs[sec][i].addr == addr + 1)
			l = g_regs[sec][i].val;
	}
	return (h < 0 || l < 0) ? -1 : (h << 8) | l;
}

/* The mode's section must set the size and line length this program
 * reckons with: with other values the ISP would wait for a frame that
 * never comes, and every time derived from the line would be wrong. */
static int check_mode_section(const char *path)
{
	int sec = mode_section();
	int w = section_reg16(sec, REG_X_OUT_SIZE), h = section_reg16(sec, REG_Y_OUT_SIZE);
	int ll = section_reg16(sec, REG_LINE_LENGTH);

	if (w == g_mode->width && h == g_mode->height && ll == (int)g_mode->line_length)
		return 0;
	fprintf(stderr, "imx708: %s: [%s] sets %dx%d with lines of %d, mode %s is %dx%d with %u\n",
		path, section_name(sec), w, h, ll, g_mode->name, g_mode->width, g_mode->height,
		g_mode->line_length);
	return -1;
}

int imx708_load_regs(const char *path)
{
	FILE *f = fopen(path, "r");
	char line[256];
	int sec = -1, lineno = 0;
	size_t cap[SEC_NUM] = {0};

	if (!f) {
		fprintf(stderr, "imx708: register settings %s: %s\n", path, strerror(errno));
		return -1;
	}
	free_regs();
	while (fgets(line, sizeof(line), f)) {
		char *p = line, name[64];
		unsigned long addr, val;
		char *end;

		lineno++;
		/* A line fgets() had to cut would be read on as a second line. */
		if (!strchr(line, '\n') && !feof(f)) {
			fprintf(stderr, "imx708: %s:%d: line too long or not text\n", path, lineno);
			goto fail;
		}
		while (*p == ' ' || *p == '\t')
			p++;
		if (*p == '#' || *p == '\n' || *p == '\r' || *p == '\0')
			continue;
		if (*p == '[') {
			int n = 0;

			if (sscanf(p, "[%63[^]\n]]%n", name, &n) != 1 || !n || !at_line_end(p + n))
				goto bad;
			sec = -1;
			for (int i = 0; i < SEC_NUM; i++)
				if (!strcmp(name, section_name(i)))
					sec = i;
			if (sec < 0)
				fprintf(stderr, "imx708: %s:%d: unknown section [%s], skipped\n", path,
					lineno, name);
			continue;
		}
		/* Two unsigned numbers and nothing else (strtoul() would also
		 * take a sign, and stop quietly before trailing text). */
		if (!isdigit((unsigned char)*p))
			goto bad;
		addr = strtoul(p, &end, 0);
		if (*end != ' ' && *end != '\t')
			goto bad;
		p = end + strspn(end, " \t");
		if (!isdigit((unsigned char)*p))
			goto bad;
		val = strtoul(p, &end, 0);
		if (!at_line_end(end) || addr > 0xffff || val > 0xff)
			goto bad;
		if (sec < 0)
			continue;
		if (g_nregs[sec] == cap[sec]) {
			size_t n = cap[sec] ? cap[sec] * 2 : 64;
			struct reg_write *r = realloc(g_regs[sec], n * sizeof(*r));

			if (!r)
				goto fail;
			g_regs[sec] = r;
			cap[sec] = n;
		}
		g_regs[sec][g_nregs[sec]++] = (struct reg_write){(uint16_t)addr, (uint8_t)val};
	}
	/* fgets() also stops on a read error: not the end of the settings. */
	if (ferror(f)) {
		fprintf(stderr, "imx708: register settings %s: %s\n", path, strerror(errno));
		goto fail;
	}
	fclose(f);
	/* Needed: the common settings, the link's and those of the mode in
	 * use; a file without the other modes' sections serves this one. */
	for (int i = 0; i < SEC_NUM; i++) {
		if ((i == SEC_COMMON || i == SEC_LINK || i == mode_section()) && !g_nregs[i]) {
			fprintf(stderr, "imx708: %s: no [%s] section\n", path, section_name(i));
			free_regs();
			return -1;
		}
	}
	if (check_mode_section(path)) {
		free_regs();
		return -1;
	}
	return 0;
bad:
	fprintf(stderr, "imx708: %s:%d: expected \"[section]\" or \"ADDRESS VALUE\"\n", path, lineno);
fail:
	fclose(f);
	free_regs();
	return -1;
}

static void write_section(VI_PIPE pipe, int sec)
{
	for (size_t i = 0; i < g_nregs[sec]; i++)
		if (imx708_write_register(pipe, g_regs[sec][i].addr, g_regs[sec][i].val) != CVI_SUCCESS)
			g_write_errors++;
}

/* ------------------------------------------------------- sensor control */

int imx708_probe(VI_PIPE pipe)
{
	int id;

	usleep(10000);
	if (i2c_open(pipe) != 0)
		return CVI_FAILURE;
	id = read16(pipe, REG_CHIP_ID);
	if (id != 0x0708) {
		fprintf(stderr, "imx708: chip id 0x%04x at 0x%02x on i2c-%d, expected 0x0708\n", id,
			g_addr, g_bus[pipe].s8I2cDev);
		return CVI_FAILURE;
	}
	/* A failed read (-1) would pass for 0xffff, i.e. a wide NoIR module,
	 * and pick the wide lens's focus map. */
	id = read16(pipe, REG_MODULE_ID);
	if (id < 0) {
		fprintf(stderr, "imx708: cannot read the module id, assuming the standard module\n");
		id = 0;
	}
	g_module_id = (CVI_U16)id;
	return CVI_SUCCESS;
}

CVI_U16 imx708_module_id(void)
{
	return g_module_id;
}

const char *imx708_model_name(void)
{
	switch (g_module_id & 0x82) {
	case 0x02:
		return "imx708_wide";
	case 0x80:
		return "imx708_noir";
	case 0x82:
		return "imx708_wide_noir";
	default:
		return "imx708";
	}
}

static void imx708_init(VI_PIPE pipe)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (i2c_open(pipe) != 0)
		return;
	write_section(pipe, SEC_COMMON);
	if (imx708_read_register(pipe, REG_PDAF_GAINS_L) == 0x40)
		write_section(pipe, SEC_PDAF);
	write_section(pipe, mode_section());
	write_section(pipe, SEC_LINK);
	/* No quad Bayer re-mosaic in a binned mode. */
	imx708_write_register(pipe, REG_LPF_INTENSITY_EN, 0x01);
	imx708_write_register(pipe, REG_ORIENTATION, g_mirror_flip[pipe] & 3);
	imx708_write_register(pipe, REG_FRAME_LENGTH, (st->u32FLStd >> 8) & 0xff);
	imx708_write_register(pipe, REG_FRAME_LENGTH + 1, st->u32FLStd & 0xff);
	imx708_write_register(pipe, REG_MODE_SELECT, 0x01);
	st->bInit = CVI_TRUE;
	if (getenv("CVI_STILL_DEBUG")) {
		usleep(100000);
		fprintf(stderr, "imx708: init, %d write errors, mode %d, frame count %d\n",
			g_write_errors, imx708_read_register(pipe, REG_MODE_SELECT),
			imx708_read_register(pipe, 0x0005));
	}
}

static void imx708_exit(VI_PIPE pipe)
{
	imx708_write_register(pipe, REG_MODE_SELECT, 0x00);
	i2c_close(pipe);
}

static void imx708_standby(VI_PIPE pipe)
{
	imx708_write_register(pipe, REG_MODE_SELECT, 0x00);
}

static void imx708_restart(VI_PIPE pipe)
{
	imx708_write_register(pipe, REG_MODE_SELECT, 0x01);
}

/* -------------------------------------------------------- AE callbacks */

static CVI_FLOAT min_fps(void)
{
	if (g_fps_fixed)
		return g_fps;
	return g_fps * frame_lines() / FRAME_LINES_MAX;
}

const struct imx708_mode *imx708_mode(void)
{
	return g_mode;
}

const struct imx708_mode *imx708_set_mode(const char *name)
{
	int w = 0, h = 0;
	char sep = 0;

	/* By name, or by size as "1536x864" or rpicam's "1536:864". */
	if (sscanf(name, "%d%c%d", &w, &sep, &h) != 3 || (sep != 'x' && sep != ':'))
		w = h = 0;
	for (size_t i = 0; i < NUM_MODES; i++) {
		if (!strcmp(name, g_modes[i].name) || (w == g_modes[i].width && h == g_modes[i].height)) {
			g_mode = &g_modes[i];
			return g_mode;
		}
	}
	return NULL;
}

const char *imx708_mode_names(void)
{
	static char names[16 * NUM_MODES];

	names[0] = '\0';
	for (size_t i = 0; i < NUM_MODES; i++)
		snprintf(names + strlen(names), sizeof(names) - strlen(names), "%s%s", i ? ", " : "",
			 g_modes[i].name);
	return names;
}

float imx708_max_fps(void)
{
	return (float)(line_rate() / frame_lines_min());
}

float imx708_set_frame_rate(float fps)
{
	double line_rate_ = line_rate();
	CVI_U32 lines;

	if (fps < 1)
		fps = 1;
	/* An even number of lines, as the exposure is (cmos_inttime_update):
	 * the longest exposure is then exactly the frame less the margin. */
	lines = (CVI_U32)(line_rate_ / fps / 2 + 0.5) * 2;
	if (lines < frame_lines_min())
		lines = frame_lines_min();
	if (lines > FRAME_LINES_MAX)
		lines = FRAME_LINES_MAX & ~1u;
	g_frame_lines = lines;
	g_fps = (CVI_FLOAT)(line_rate_ / lines);
	g_fps_fixed = 1;
	return g_fps;
}

int imx708_get_timing(VI_PIPE pipe, struct imx708_timing *t)
{
	int fl = -1, exp = -1;

	/* The ISP writes these registers from the kernel at the same time:
	 * read until two readings agree. */
	for (int i = 0; i < 4; i++) {
		int fl2 = read16(pipe, REG_FRAME_LENGTH), exp2 = read16(pipe, REG_EXPOSURE);

		if (fl2 >= 0 && exp2 >= 0 && fl2 == fl && exp2 == exp)
			break;
		fl = fl2;
		exp = exp2;
	}
	if (fl <= 0 || exp < 0)
		return -1;
	t->frame_lines = (unsigned)fl;
	t->exposure_lines = (unsigned)exp;
	t->margin_lines = EXPOSURE_OFFSET;
	t->line_us = 1e6 / line_rate();
	return 0;
}

static CVI_S32 cmos_get_ae_default(VI_PIPE pipe, AE_SENSOR_DEFAULT_S *d)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (!st || !d)
		return CVI_FAILURE;
	d->u32FullLinesStd = st->u32FLStd;
	d->u32FlickerFreq = 50 * 256;
	d->u32FullLinesMax = FRAME_LINES_MAX;
	d->u32HmaxTimes = 1000000 / (st->u32FLStd * g_fps);

	d->stIntTimeAccu.enAccuType = AE_ACCURACY_LINEAR;
	d->stIntTimeAccu.f32Accuracy = 2;
	d->stIntTimeAccu.f32Offset = 0;
	d->stAgainAccu.enAccuType = AE_ACCURACY_TABLE;
	d->stAgainAccu.f32Accuracy = 1;
	d->stDgainAccu.enAccuType = AE_ACCURACY_TABLE;
	d->stDgainAccu.f32Accuracy = 1;

	d->u32ISPDgainShift = 8;
	d->u32MinISPDgainTarget = 1 << d->u32ISPDgainShift;
	d->u32MaxISPDgainTarget = 2 << d->u32ISPDgainShift;
	d->u32LinesPer500ms =
		g_lines_per_500ms[pipe] ? g_lines_per_500ms[pipe] : st->u32FLStd * g_fps / 2;
	d->u32SnsStableFrame = 0;
	d->u8AERunInterval = 1;

	d->f32Fps = g_fps;
	d->f32MinFps = min_fps();
	d->au8HistThresh[0] = 0xd;
	d->au8HistThresh[1] = 0x28;
	d->au8HistThresh[2] = 0x60;
	d->au8HistThresh[3] = 0x80;

	d->u32MinAgain = 1024 * 1024 / (1024 - AGAIN_CODE_MIN);
	d->u32MaxAgain = 1024 * 1024 / (1024 - AGAIN_CODE_MAX);
	d->u32MinAgainTarget = d->u32MinAgain;
	d->u32MaxAgainTarget = d->u32MaxAgain;
	d->u32MinDgain = 1024;
	d->u32MaxDgain = 1024;
	d->u32MinDgainTarget = 1024;
	d->u32MaxDgainTarget = 1024;

	d->u8AeCompensation = 40;
	d->u32InitAESpeed = 64;
	d->u32InitAETolerance = 5;
	d->u32AEResponseFrame = 4;
	d->enAeExpMode = AE_EXP_HIGHLIGHT_PRIOR;
	d->u32InitExposure = g_init_exposure[pipe] ? g_init_exposure[pipe] : 76151;

	d->u32MinIntTime = EXPOSURE_MIN;
	d->u32MaxIntTime = st->u32FLStd - EXPOSURE_OFFSET;
	d->u32MinIntTimeTarget = EXPOSURE_MIN;
	d->u32MaxIntTimeTarget = FRAME_LINES_MAX - EXPOSURE_OFFSET;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_fps_set(VI_PIPE pipe, CVI_FLOAT fps, AE_SENSOR_DEFAULT_S *d)
{
	ISP_SNS_STATE_S *st = g_state[pipe];
	ISP_SNS_REGS_INFO_S *regs;
	CVI_U32 lines;

	if (!st || !d)
		return CVI_FAILURE;
	if (fps > g_fps + 0.01f || fps < min_fps() - 0.01f) {
		fprintf(stderr, "imx708: unsupported fps %f\n", fps);
		return CVI_FAILURE;
	}
	lines = (CVI_U32)(frame_lines() * g_fps / fps);
	if (lines < frame_lines())
		lines = frame_lines();
	if (lines > FRAME_LINES_MAX)
		lines = FRAME_LINES_MAX;
	st->u32FLStd = lines;
	regs = &st->astSyncInfo[0].snsCfg;
	regs->astI2cData[R_FL_H].u32Data = (lines >> 8) & 0xff;
	regs->astI2cData[R_FL_L].u32Data = lines & 0xff;

	d->f32Fps = fps;
	d->u32LinesPer500ms = lines * fps / 2;
	d->u32FullLinesStd = lines;
	d->u32MaxIntTime = lines - EXPOSURE_OFFSET;
	st->au32FL[0] = lines;
	d->u32FullLines = lines;
	d->u32HmaxTimes = 1000000 / (lines * fps);
	return CVI_SUCCESS;
}

static CVI_S32 cmos_inttime_update(VI_PIPE pipe, CVI_U32 *int_time)
{
	ISP_SNS_STATE_S *st = g_state[pipe];
	ISP_SNS_REGS_INFO_S *regs;
	CVI_U32 t, max;

	if (!st || !int_time)
		return CVI_FAILURE;
	t = int_time[0] & ~1u;
	max = st->au32FL[0] - EXPOSURE_OFFSET;
	if (t > max)
		t = max;
	if (t < EXPOSURE_MIN)
		t = EXPOSURE_MIN;
	int_time[0] = t;
	regs = &st->astSyncInfo[0].snsCfg;
	regs->astI2cData[R_EXP_H].u32Data = (t >> 8) & 0xff;
	regs->astI2cData[R_EXP_L].u32Data = t & 0xff;
	return CVI_SUCCESS;
}

/* Linear gain (1024 = 1x) to the sensor's analogue gain code and back. */
static CVI_U32 again_code(CVI_U32 lin)
{
	CVI_U32 code;

	if (lin <= 1024)
		return AGAIN_CODE_MIN;
	code = 1024 - (1024u * 1024u + lin / 2) / lin;
	if (code < AGAIN_CODE_MIN)
		code = AGAIN_CODE_MIN;
	if (code > AGAIN_CODE_MAX)
		code = AGAIN_CODE_MAX;
	return code;
}

static CVI_U32 again_lin(CVI_U32 code)
{
	return 1024u * 1024u / (1024 - code);
}

static CVI_S32 cmos_again_calc_table(VI_PIPE pipe, CVI_U32 *lin, CVI_U32 *db)
{
	CVI_U32 code;

	(void)pipe;
	if (!lin || !db)
		return CVI_FAILURE;
	code = again_code(*lin);
	*lin = again_lin(code);
	*db = code;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_dgain_calc_table(VI_PIPE pipe, CVI_U32 *lin, CVI_U32 *db)
{
	(void)pipe;
	if (!lin || !db)
		return CVI_FAILURE;
	*lin = 1024;
	*db = 0;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_gains_update(VI_PIPE pipe, CVI_U32 *again, CVI_U32 *dgain)
{
	ISP_SNS_STATE_S *st = g_state[pipe];
	ISP_SNS_REGS_INFO_S *regs;
	CVI_U32 code;

	(void)dgain;
	if (!st || !again)
		return CVI_FAILURE;
	/* With AE_ACCURACY_TABLE the AE hands back the "dB" value from the
	 * table function, which here is the sensor's gain code. */
	code = again[0];
	if (code < AGAIN_CODE_MIN)
		code = AGAIN_CODE_MIN;
	if (code > AGAIN_CODE_MAX)
		code = AGAIN_CODE_MAX;
	regs = &st->astSyncInfo[0].snsCfg;
	regs->astI2cData[R_AGAIN_H].u32Data = (code >> 8) & 0xff;
	regs->astI2cData[R_AGAIN_L].u32Data = code & 0xff;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_init_ae_exp_function(AE_SENSOR_EXP_FUNC_S *f)
{
	if (!f)
		return CVI_FAILURE;
	memset(f, 0, sizeof(*f));
	f->pfn_cmos_get_ae_default = cmos_get_ae_default;
	f->pfn_cmos_fps_set = cmos_fps_set;
	f->pfn_cmos_inttime_update = cmos_inttime_update;
	f->pfn_cmos_gains_update = cmos_gains_update;
	f->pfn_cmos_again_calc_table = cmos_again_calc_table;
	f->pfn_cmos_dgain_calc_table = cmos_dgain_calc_table;
	return CVI_SUCCESS;
}

/* ------------------------------------------------------- AWB callbacks */

static CVI_S32 cmos_get_awb_default(VI_PIPE pipe, AWB_SENSOR_DEFAULT_S *d)
{
	(void)pipe;
	if (!d)
		return CVI_FAILURE;
	memset(d, 0, sizeof(*d));
	d->u16InitGgain = 1024;
	d->u8AWBRunInterval = 1;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_init_awb_exp_function(AWB_SENSOR_EXP_FUNC_S *f)
{
	if (!f)
		return CVI_FAILURE;
	memset(f, 0, sizeof(*f));
	f->pfn_cmos_get_awb_default = cmos_get_awb_default;
	return CVI_SUCCESS;
}

/* ------------------------------------------------------- ISP callbacks */

static CVI_S32 cmos_get_isp_default(VI_PIPE pipe, ISP_CMOS_DEFAULT_S *d)
{
	(void)pipe;
	memset(d, 0, sizeof(*d));
	return CVI_SUCCESS;
}

/* Black level 64 of 1023 (10-bit), i.e. 256 in the ISP's 12-bit range. */
#define BLC 256

static CVI_S32 cmos_get_blc_default(VI_PIPE pipe, ISP_CMOS_BLACK_LEVEL_S *blc)
{
	ISP_BLACK_LEVEL_ATTR_S *a;

	(void)pipe;
	if (!blc)
		return CVI_FAILURE;
	memset(blc, 0, sizeof(*blc));
	blc->bUpdate = CVI_TRUE;
	a = &blc->blcAttr;
	a->Enable = 1;
	a->enOpType = OP_TYPE_AUTO;
	a->stManual.OffsetR = a->stManual.OffsetGr = BLC;
	a->stManual.OffsetGb = a->stManual.OffsetB = BLC;
	for (int i = 0; i < ISP_AUTO_ISO_STRENGTH_NUM; i++) {
		a->stAuto.OffsetR[i] = a->stAuto.OffsetGr[i] = BLC;
		a->stAuto.OffsetGb[i] = a->stAuto.OffsetB[i] = BLC;
	}
	return CVI_SUCCESS;
}

static CVI_S32 cmos_get_wdr_size(VI_PIPE pipe, ISP_SNS_ISP_INFO_S *cfg)
{
	(void)pipe;
	cfg->frm_num = 1;
	memset(&cfg->img_size[0], 0, sizeof(cfg->img_size[0]));
	cfg->img_size[0].stSnsSize.u32Width = g_mode->width;
	cfg->img_size[0].stSnsSize.u32Height = g_mode->height;
	cfg->img_size[0].stWndRect.u32Width = g_mode->width;
	cfg->img_size[0].stWndRect.u32Height = g_mode->height;
	cfg->img_size[0].stMaxSize.u32Width = g_mode->width;
	cfg->img_size[0].stMaxSize.u32Height = g_mode->height;
	return CVI_SUCCESS;
}

static CVI_S32 cmos_set_wdr_mode(VI_PIPE pipe, CVI_U8 mode)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (!st)
		return CVI_FAILURE;
	if (mode != WDR_MODE_NONE) {
		fprintf(stderr, "imx708: only linear mode\n");
		return CVI_FAILURE;
	}
	st->bSyncInit = CVI_FALSE;
	st->u8ImgMode = 0;
	st->enWDRMode = WDR_MODE_NONE;
	st->u32FLStd = frame_lines();
	st->au32FL[0] = st->au32FL[1] = st->u32FLStd;
	memset(st->au32WDRIntTime, 0, sizeof(st->au32WDRIntTime));
	return CVI_SUCCESS;
}

static CVI_S32 cmos_get_sns_regs_info(VI_PIPE pipe, ISP_SNS_SYNC_INFO_S *out)
{
	ISP_SNS_STATE_S *st = g_state[pipe];
	ISP_SNS_SYNC_INFO_S *cur, *prev;
	ISP_I2C_DATA_S *d;

	if (!st || !out)
		return CVI_FAILURE;
	cur = &st->astSyncInfo[0];
	prev = &st->astSyncInfo[1];
	d = cur->snsCfg.astI2cData;

	if (!st->bSyncInit || !out->snsCfg.bConfig) {
		static const CVI_U32 addr[R_NUM] = {
			[R_EXP_H] = REG_EXPOSURE,         [R_EXP_L] = REG_EXPOSURE + 1,
			[R_AGAIN_H] = REG_ANALOG_GAIN,    [R_AGAIN_L] = REG_ANALOG_GAIN + 1,
			[R_FL_H] = REG_FRAME_LENGTH,      [R_FL_L] = REG_FRAME_LENGTH + 1,
		};

		cur->snsCfg.enSnsType = SNS_I2C_TYPE;
		cur->snsCfg.unComBus.s8I2cDev = g_bus[pipe].s8I2cDev;
		cur->snsCfg.u8Cfg2ValidDelayMax = 0;
		cur->snsCfg.use_snsr_sram = CVI_TRUE;
		cur->snsCfg.u32RegNum = R_NUM;
		for (int i = 0; i < R_NUM; i++) {
			d[i].bUpdate = CVI_TRUE;
			d[i].u8DevAddr = g_addr;
			d[i].u32AddrByteNum = 2;
			d[i].u32DataByteNum = 1;
			d[i].u32RegAddr = addr[i];
		}
		st->bSyncInit = CVI_TRUE;
		cur->snsCfg.need_update = CVI_TRUE;
		cmos_get_wdr_size(pipe, &cur->ispCfg);
		cur->ispCfg.need_update = CVI_TRUE;
	} else {
		cur->snsCfg.need_update = CVI_FALSE;
		for (CVI_U32 i = 0; i < cur->snsCfg.u32RegNum; i++) {
			d[i].bUpdate = d[i].u32Data != prev->snsCfg.astI2cData[i].u32Data;
			if (d[i].bUpdate)
				cur->snsCfg.need_update = CVI_TRUE;
		}
		cur->ispCfg.need_update = CVI_FALSE;
	}
	out->snsCfg.bConfig = CVI_FALSE;
	memcpy(out, cur, sizeof(*out));
	memcpy(prev, cur, sizeof(*prev));
	st->au32FL[1] = st->au32FL[0];
	return CVI_SUCCESS;
}

static CVI_S32 cmos_set_image_mode(VI_PIPE pipe, ISP_CMOS_SENSOR_IMAGE_MODE_S *m)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (!st || !m)
		return CVI_FAILURE;
	st->bSyncInit = CVI_FALSE;
	if (m->u16Width != g_mode->width || m->u16Height != g_mode->height ||
	    m->f32Fps > g_fps + 0.01f) {
		fprintf(stderr, "imx708: unsupported mode %ux%u@%.1f\n", m->u16Width, m->u16Height,
			m->f32Fps);
		return CVI_FAILURE;
	}
	st->u8ImgMode = 0;
	return CVI_SUCCESS;
}

static CVI_VOID sensor_global_init(VI_PIPE pipe)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (!st)
		return;
	st->bInit = CVI_FALSE;
	st->bSyncInit = CVI_FALSE;
	st->u8ImgMode = 0;
	st->enWDRMode = WDR_MODE_NONE;
	st->u32FLStd = frame_lines();
	st->au32FL[0] = st->au32FL[1] = st->u32FLStd;
	memset(&st->astSyncInfo[0], 0, sizeof(st->astSyncInfo[0]));
	memset(&st->astSyncInfo[1], 0, sizeof(st->astSyncInfo[1]));
}

static CVI_S32 cmos_init_sensor_exp_function(ISP_SENSOR_EXP_FUNC_S *f)
{
	if (!f)
		return CVI_FAILURE;
	memset(f, 0, sizeof(*f));
	f->pfn_cmos_sensor_init = imx708_init;
	f->pfn_cmos_sensor_exit = imx708_exit;
	f->pfn_cmos_sensor_global_init = sensor_global_init;
	f->pfn_cmos_set_image_mode = cmos_set_image_mode;
	f->pfn_cmos_set_wdr_mode = cmos_set_wdr_mode;
	f->pfn_cmos_get_isp_default = cmos_get_isp_default;
	f->pfn_cmos_get_isp_black_level = cmos_get_blc_default;
	f->pfn_cmos_get_sns_reg_info = cmos_get_sns_regs_info;
	return CVI_SUCCESS;
}

/* ------------------------------------------------------- sensor object */

static CVI_VOID sensor_mirror_flip(VI_PIPE pipe, ISP_SNS_MIRRORFLIP_TYPE_E mf)
{
	ISP_SNS_STATE_S *st = g_state[pipe];

	if (st && st->bInit && g_mirror_flip[pipe] != mf) {
		imx708_write_register(pipe, REG_ORIENTATION, mf & 3);
		g_mirror_flip[pipe] = mf;
	}
}

static CVI_S32 sensor_rx_attr(VI_PIPE pipe, SNS_COMBO_DEV_ATTR_S *rx)
{
	(void)pipe;
	if (!rx)
		return CVI_FAILURE;
	memcpy(rx, &g_rx_attr, sizeof(*rx));
	rx->img_size.width = g_mode->width;
	rx->img_size.height = g_mode->height;
	rx->mipi_attr.wdr_mode = CVI_MIPI_WDR_MODE_NONE;
	return CVI_SUCCESS;
}

static CVI_S32 sensor_patch_rx_attr(RX_INIT_ATTR_S *init)
{
	if (!init)
		return CVI_FAILURE;
	if (init->stMclkAttr.bMclkEn) {
		g_rx_attr.mclk.cam = init->stMclkAttr.u8Mclk;
		g_rx_attr.mclk.freq = CAMPLL_FREQ_24M;
	}
	if (init->MipiDev >= VI_MAX_DEV_NUM)
		return CVI_SUCCESS;
	g_rx_attr.devno = init->MipiDev;
	for (int i = 0; i < MIPI_LANE_NUM + 1; i++) {
		g_rx_attr.mipi_attr.lane_id[i] = init->as16LaneId[i];
		g_rx_attr.mipi_attr.pn_swap[i] = init->as8PNSwap[i];
	}
	return CVI_SUCCESS;
}

static CVI_VOID sensor_patch_i2c_addr(CVI_S32 addr)
{
	if (addr > 0 && addr < 0x80)
		g_addr = (CVI_U8)addr;
}

static CVI_S32 sensor_set_bus_info(VI_PIPE pipe, ISP_SNS_COMMBUS_U bus)
{
	g_bus[pipe].s8I2cDev = bus.s8I2cDev;
	return CVI_SUCCESS;
}

static CVI_S32 sensor_set_init(VI_PIPE pipe, ISP_INIT_ATTR_S *a)
{
	if (!a)
		return CVI_FAILURE;
	g_init_exposure[pipe] = a->u32Exposure;
	g_lines_per_500ms[pipe] = a->u32LinesPer500ms;
	return CVI_SUCCESS;
}

static CVI_S32 sensor_register_callback(VI_PIPE pipe, ALG_LIB_S *ae, ALG_LIB_S *awb)
{
	ISP_SENSOR_REGISTER_S isp;
	AE_SENSOR_REGISTER_S aer;
	AWB_SENSOR_REGISTER_S awbr;
	ISP_SNS_ATTR_INFO_S info = {.eSensorId = IMX708_ID};
	CVI_S32 ret;

	if (!ae || !awb)
		return CVI_FAILURE;
	if (!g_state[pipe]) {
		g_state[pipe] = calloc(1, sizeof(ISP_SNS_STATE_S));
		if (!g_state[pipe])
			return CVI_FAILURE;
	}
	ret = cmos_init_sensor_exp_function(&isp.stSnsExp);
	ret |= CVI_ISP_SensorRegCallBack(pipe, &info, &isp);
	if (ret != CVI_SUCCESS)
		return ret;
	ret = cmos_init_ae_exp_function(&aer.stAeExp);
	ret |= CVI_AE_SensorRegCallBack(pipe, ae, &info, &aer);
	if (ret != CVI_SUCCESS)
		return ret;
	ret = cmos_init_awb_exp_function(&awbr.stAwbExp);
	ret |= CVI_AWB_SensorRegCallBack(pipe, awb, &info, &awbr);
	return ret;
}

static CVI_S32 sensor_unregister_callback(VI_PIPE pipe, ALG_LIB_S *ae, ALG_LIB_S *awb)
{
	CVI_ISP_SensorUnRegCallBack(pipe, IMX708_ID);
	CVI_AE_SensorUnRegCallBack(pipe, ae, IMX708_ID);
	CVI_AWB_SensorUnRegCallBack(pipe, awb, IMX708_ID);
	free(g_state[pipe]);
	g_state[pipe] = NULL;
	return CVI_SUCCESS;
}

ISP_SNS_OBJ_S stSnsImx708_Obj = {
	.pfnRegisterCallback = sensor_register_callback,
	.pfnUnRegisterCallback = sensor_unregister_callback,
	.pfnStandby = imx708_standby,
	.pfnRestart = imx708_restart,
	.pfnMirrorFlip = sensor_mirror_flip,
	.pfnWriteReg = imx708_write_register,
	.pfnReadReg = imx708_read_register,
	.pfnSetBusInfo = sensor_set_bus_info,
	.pfnSetInit = sensor_set_init,
	.pfnPatchRxAttr = sensor_patch_rx_attr,
	.pfnPatchI2cAddr = sensor_patch_i2c_addr,
	.pfnGetRxAttr = sensor_rx_attr,
	.pfnExpSensorCb = cmos_init_sensor_exp_function,
	.pfnExpAeCb = cmos_init_ae_exp_function,
	.pfnSnsProbe = imx708_probe,
};
