// The org.kde.desktop Quick style draws with QStyle, which needs Qt Widgets' QApplication, not
// QGuiApplication (not exposed by cxx-qt-lib).
#pragma once

#include <QtWidgets/QApplication>
#include <cstdint>
#include <memory>

#include "rust/cxx.h"

std::unique_ptr<QApplication> fcq_new_application(const rust::Vec<rust::String>& args, rust::Str id, rust::Str appId, rust::Str displayName, rust::Str version);
// 0: another start is running (this one quits), 1: listening, 2: can't listen (starts anyway).
int fcq_single_instance(QApplication& app, rust::Str dir);
int fcq_exec(QApplication& app);

bool fcq_has_theme_icon(rust::Str name);
bool fcq_own_icons();
bool fcq_tint_icon(rust::Str name);
bool fcq_spell_supported();
// QML gets QStyleHints' delay as a std::chrono value it can't read.
int fcq_tool_tip_delay();
void fcq_open_window(QObject* popup);

std::int64_t fcq_ms_since_wheel();

void fcq_set_clipboard(rust::Str text);
rust::String fcq_clipboard_text();

rust::String fcq_translate(rust::Str context, rust::Str text, int n);

rust::String fcq_theme_color(rust::Str role);

void fcq_set_proxy(rust::Str mode, rust::Str host, std::uint16_t port, rust::Str user, rust::Str password);

void fcq_apply_look(rust::Str colors, double pointSize, rust::Str cache);

std::uint64_t fcq_free_space(rust::Str path);

rust::String fcq_clock(std::int64_t secs, rust::Str mode);
