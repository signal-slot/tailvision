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

int imx708_write_register(VI_PIPE pipe, int addr, int data);
int imx708_read_register(VI_PIPE pipe, int addr);

#endif /* IMX708_H */
