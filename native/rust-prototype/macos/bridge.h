#pragma once
#include <stddef.h>
#include <stdint.h>
// Only the trusted ScreenSaverView shim calls these synchronous functions on
// the AppKit main thread. The layer remains alive until destroy returns.
typedef struct { uint32_t id; double scale; } MathSaverScreen;
uint8_t mathsaver_should_render(uint32_t current, const MathSaverScreen *screens, size_t count, uint8_t preview);
void *mathsaver_create(void *metalLayer, uint32_t width, uint32_t height);
uint8_t mathsaver_draw(void *host, uint32_t width, uint32_t height);
void mathsaver_destroy(void *host);
