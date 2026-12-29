#pragma once
#include <stdbool.h>
#include <stdint.h>

// Pure, bounded view-state decisions. The AppKit shim owns subscriptions,
// current screen metadata, visibility observation, GPU objects and host clock.
typedef struct {
    uint32_t display;
    bool known;
    bool selected;
    bool attempted;
} MathSaverDecision;

static inline bool mathsaver_reselect(MathSaverDecision *state, uint32_t display, bool selected) {
    bool changed = !state->known || state->display != display || state->selected != selected;
    if (changed) {
        state->display = display;
        state->known = true;
        state->selected = selected;
        state->attempted = false;
    }
    return changed;
}

static inline void mathsaver_reset_decision(MathSaverDecision *state) {
    *state = (MathSaverDecision){0};
}

static inline bool mathsaver_view_visible(bool hasWindow, bool hidden, bool windowVisible,
                                          bool occlusionVisible, bool preview) {
    return hasWindow && !hidden && windowVisible && (preview || occlusionVisible);
}

static inline bool mathsaver_can_initialize(const MathSaverDecision *state, bool visible) {
    return state->known && state->selected && !state->attempted && visible;
}
