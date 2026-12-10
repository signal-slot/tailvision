// SPDX-License-Identifier: MIT
/*
 * The board's libisp.so calls __sync_fetch_and_add_1 and
 * __sync_fetch_and_and_1, which the toolchain's libgcc keeps hidden, so a
 * program linking libisp.so dynamically must export them itself.
 */
#include <stdint.h>

#define EXPORT __attribute__((visibility("default")))

uint8_t sync_add_1(volatile uint8_t *p, uint8_t v) __asm__("__sync_fetch_and_add_1");
uint8_t sync_and_1(volatile uint8_t *p, uint8_t v) __asm__("__sync_fetch_and_and_1");

EXPORT uint8_t sync_add_1(volatile uint8_t *p, uint8_t v)
{
	return __atomic_fetch_add(p, v, __ATOMIC_SEQ_CST);
}

EXPORT uint8_t sync_and_1(volatile uint8_t *p, uint8_t v)
{
	return __atomic_fetch_and(p, v, __ATOMIC_SEQ_CST);
}
