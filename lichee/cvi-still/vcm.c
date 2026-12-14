// SPDX-License-Identifier: MIT
/*
 * DW9807 voice coil driver for the Camera Module 3 lens.
 *
 * Register use follows the chip's public behaviour: CTL (0x02) bit 0 powers
 * the driver down, MSB/LSB (0x03/0x04) take a 10-bit position.
 * The dioptre-to-code maps are those of libcamera's tuning files
 * (ipa/rpi/vc4/data/imx708.json and imx708_wide.json, "rpi.af" "map"):
 * standard lens 0 dpt = 445, 15 dpt = 925; wide 0 dpt = 420, 35 dpt = 920,
 * linear in between. The usable range is that of their macro mode:
 * up to 15 dpt (standard) and 32 dpt (wide).
 */
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <linux/i2c-dev.h>

#include "vcm.h"

#define DW9807_ADDR 0x0c
#define DW9807_CTL 0x02
#define DW9807_MSB 0x03
#define DW9807_MAX 1023

static int g_fd = -1;
static int g_code = -1;
static float g_code0 = 445, g_code_far = 925, g_dpt_far = 15, g_dpt_max = 15;

static int wr(unsigned char reg, const unsigned char *data, int n)
{
	unsigned char buf[3];

	buf[0] = reg;
	memcpy(buf + 1, data, n);
	return write(g_fd, buf, n + 1) == n + 1 ? 0 : -1;
}

int vcm_open(int i2c_bus, unsigned module_id)
{
	char dev[16];
	unsigned char on = 0x00;

	if (g_fd >= 0)
		return 0;
	if (module_id & 0x02)
		g_code0 = 420, g_code_far = 920, g_dpt_far = 35, g_dpt_max = 32;
	snprintf(dev, sizeof(dev), "/dev/i2c-%d", i2c_bus);
	g_fd = open(dev, O_RDWR);
	if (g_fd < 0)
		return -1;
	if (ioctl(g_fd, I2C_SLAVE_FORCE, DW9807_ADDR) < 0 || wr(DW9807_CTL, &on, 1) < 0) {
		fprintf(stderr, "cvi-still: no lens driver at 0x%02x on %s\n", DW9807_ADDR, dev);
		close(g_fd);
		g_fd = -1;
		return -1;
	}
	usleep(200);
	return 0;
}

void vcm_close(void)
{
	unsigned char off = 0x01;

	if (g_fd < 0)
		return;
	wr(DW9807_CTL, &off, 1);
	close(g_fd);
	g_fd = -1;
	g_code = -1;
}

int vcm_set_code(int code)
{
	unsigned char v[2];

	if (code < 0)
		code = 0;
	if (code > DW9807_MAX)
		code = DW9807_MAX;
	if (g_fd < 0)
		return -1;
	v[0] = (code >> 8) & 0x03;
	v[1] = code & 0xff;
	if (wr(DW9807_MSB, v, 2) < 0)
		return -1;
	g_code = code;
	return 0;
}

int vcm_code_for(float dioptres)
{
	/* A little past the tuning's infinity is allowed: autofocus searches
	 * there (see AF_PAST_INFINITY), and a locked position must come back.
	 * NaN passes both bounds and would make the conversion undefined. */
	if (isnan(dioptres))
		dioptres = VCM_DEFAULT_DIOPTRES;
	if (dioptres < VCM_MIN_DIOPTRES)
		dioptres = VCM_MIN_DIOPTRES;
	if (dioptres > g_dpt_max)
		dioptres = g_dpt_max;
	return (int)(g_code0 + (g_code_far - g_code0) * dioptres / g_dpt_far + 0.5f);
}

float vcm_dioptres_for(int code)
{
	return (code - g_code0) * g_dpt_far / (g_code_far - g_code0);
}

float vcm_max_dioptres(void)
{
	return g_dpt_max;
}
