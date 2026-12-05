# PLATFORM-RUNTIME-MAC provenance

WP6's temporary display helper is repository test and capture tooling. Its runtime
Objective-C declarations were checked against the
[Chromium macOS test helper](https://chromium.googlesource.com/chromium/src/+/main/ui/display/mac/test/virtual_display_util_mac.mm)
and the [DeskPad screen controller](https://github.com/Stengo/DeskPad/blob/main/DeskPad/Frontend/Screen/ScreenViewController.swift)
identified in the module design. Thrum's launcher, ownership, teardown and proof
code are local. Neither project is a dependency and the helper is not part of the
engine, installed CLI or exported games.
