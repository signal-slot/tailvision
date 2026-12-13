// SPDX-License-Identifier: MIT
/* DW9807 voice coil on the Camera Module 3 (I2C 0x0c, beside the IMX708). */
#ifndef VCM_H
#define VCM_H

/* Lens positions in dioptres, as libcamera gives them (0 = infinity). */
#define VCM_DEFAULT_DIOPTRES 1.0f
/* Past infinity: a module's far focus can lie a little beyond the tuning's. */
#define VCM_MIN_DIOPTRES -3.0f

int vcm_open(int i2c_bus, unsigned module_id);
void vcm_close(void);
int vcm_set_code(int code);
int vcm_code_for(float dioptres);
float vcm_dioptres_for(int code);
/* The far end of the lens's range (after vcm_open). */
float vcm_max_dioptres(void);

#endif /* VCM_H */
