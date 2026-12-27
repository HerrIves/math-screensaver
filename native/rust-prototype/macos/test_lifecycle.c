#include "lifecycle.h"
#include <assert.h>
int main(void) {
    MathSaverDecision d = {0};
    // Secondary starts black, then selected display disconnects. The surviving
    // view's own native display ID is unchanged but the decision must update.
    assert(mathsaver_reselect(&d, 42, false));
    assert(!mathsaver_can_initialize(&d, true));
    assert(mathsaver_reselect(&d, 42, true));
    assert(mathsaver_can_initialize(&d, true));
    d.attempted = true;
    // Redundant topology/backing changes do not churn GPU or retry failures.
    assert(!mathsaver_reselect(&d, 42, true));
    assert(!mathsaver_can_initialize(&d, true));
    // Selected monitor becomes a black secondary; previous surface must drop.
    assert(mathsaver_reselect(&d, 42, false));
    assert(!mathsaver_can_initialize(&d, true));
    assert(mathsaver_reselect(&d, 17, true));
    assert(!mathsaver_can_initialize(&d, false));
    assert(mathsaver_can_initialize(&d, true));
    // An occluded full-screen view must not draw; preview ignores only occlusion,
    // never an actually hidden/detached/not-visible window.
    assert(!mathsaver_view_visible(true, false, true, false, false));
    assert(mathsaver_view_visible(true, false, true, false, true));
    assert(!mathsaver_view_visible(true, true, true, true, true));
    assert(!mathsaver_view_visible(true, false, false, true, true));
    assert(!mathsaver_view_visible(false, false, true, true, true));
    assert(mathsaver_view_visible(true, false, true, true, false));
    mathsaver_reset_decision(&d);
    assert(!mathsaver_can_initialize(&d, true));
    assert(mathsaver_reselect(&d, 17, true));
    assert(mathsaver_can_initialize(&d, true));
    return 0;
}
