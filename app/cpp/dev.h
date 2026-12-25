#pragma once

#include <cstdint>

#include "rust/cxx.h"

void fcq_send_key(int key, int modifiers);
// Mouse event at x, y in the last shown window: 0 move, 1 press, 3 release (left button), 4/5 wheel
// down/up a notch, 8/9 middle button press/release.
void fcq_dev_mouse(int what, double x, double y);

void fcq_count_frames();
std::uint64_t fcq_frames();

bool fcq_grab_window(rust::Str path);
