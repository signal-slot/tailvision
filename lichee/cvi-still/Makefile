# SPDX-License-Identifier: MIT
#
# cvi-still for the LicheeRV Nano (SG2002, riscv64 musl).
#
#   ../fetch-sdk.sh && make     (or: make SDK=<LicheeRV-Nano-Build checkout> SYSROOT=<dir>)
#
# SDK supplies the middleware and kernel uapi headers; SYSROOT/lib holds the
# board's /mnt/system/usr/lib (libsys.so, libisp.so, libvenc.so, ...), which
# cvi-still links against and finds at run time there (rpath).

CACHE ?= $(or $(LICHEE_CACHE),$(HOME)/.cache/tailvision-lichee)
SDK ?= $(CACHE)/sdk
SYSROOT ?= $(CACHE)/sysroot
CROSS ?= $(CACHE)/host-tools/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-
CC = $(CROSS)gcc

MW = $(SDK)/middleware/v2
KINC = $(SDK)/osdrv/interdrv/v2/include
# A command-line CFLAGS (e.g. make CFLAGS="-O1") replaces only the optimisation
# flags: the "override" below keeps the arch, define and include flags.
CFLAGS ?= -O2 -g
override CFLAGS += -mcpu=c906fdv -march=rv64imafdcv0p7xthead -mcmodel=medany -mabi=lp64d \
	-std=gnu11 -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers \
	-DARCH_SG200X -D__SOC_MARS__ -DF10 \
	-I$(MW)/include -I$(MW)/include/isp/sg200x \
	-I$(KINC)/common/uapi -I$(KINC)/chip/mars/uapi
LDFLAGS += -L$(SYSROOT)/lib -L$(SYSROOT)/lib/3rd -Wl,-rpath-link,$(SYSROOT)/lib \
	-Wl,-rpath-link,$(SYSROOT)/lib/3rd -rdynamic \
	-Wl,-rpath,/mnt/system/usr/lib:/mnt/system/usr/lib/3rd
LDLIBS = -Wl,--start-group -lsys -lisp -lisp_algo -lae -lawb -laf -lcvi_bin -lcvi_bin_isp \
	-lvenc -lvpu -lmisc -Wl,--end-group -lini -latomic -lpthread -lm -ldl

OBJS = cvi-still.o imx708.o vcm.o atomic.o

cvi-still: $(OBJS)
	$(CC) $(CFLAGS) $(LDFLAGS) -o $@ $(OBJS) $(LDLIBS)

$(OBJS): imx708.h vcm.h

# The register settings (GPL-2.0) are a separate file beside the program.
DESTDIR ?=
install: cvi-still
	install -D -m 755 cvi-still $(DESTDIR)/usr/bin/cvi-still
	install -D -m 644 imx708.regs $(DESTDIR)/usr/share/cvi-still/imx708.regs

clean:
	rm -f cvi-still $(OBJS)

.PHONY: install clean
