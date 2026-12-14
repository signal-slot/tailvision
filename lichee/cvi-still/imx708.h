// SPDX-License-Identifier: MIT
/* Sony IMX708 sensor object for the SG2002 ISP (see imx708.c). */
#ifndef IMX708_H
#define IMX708_H

#include "cvi_sns_ctrl.h"

#define IMX708_WIDTH 2304
#define IMX708_HEIGHT 1296

extern ISP_SNS_OBJ_S stSnsImx708_Obj;

/* Where cvi-still looks for the sensor's start-up register settings. */
#define IMX708_REGS_PATH "/usr/share/cvi-still/imx708.regs"

/* Reads the register settings (see imx708.regs); before the sensor starts. */
int imx708_load_regs(const char *path);

/* After a successful probe: the module ID register and the name libcamera
 * would give the module ("imx708", "imx708_wide", "imx708_noir", ...). */
CVI_U16 imx708_module_id(void);
const char *imx708_model_name(void);

/* Video: the sensor's frame rate, fixed (AE no longer lengthens the frame).
 * Call before the sensor starts. Rates above imx708_max_fps() are clamped;
 * returns the rate the frame length gives. Without this call: 30 fps. */
float imx708_set_frame_rate(float fps);
float imx708_max_fps(void);

/* What the sensor's registers hold now: frame length and exposure in lines,
 * the lines the exposure must stay short of the frame, and a line's time. */
struct imx708_timing {
	unsigned frame_lines;
	unsigned exposure_lines;
	unsigned margin_lines;
	double line_us;
};
int imx708_get_timing(VI_PIPE pipe, struct imx708_timing *t);

int imx708_write_register(VI_PIPE pipe, int addr, int data);
int imx708_read_register(VI_PIPE pipe, int addr);

#endif /* IMX708_H */
