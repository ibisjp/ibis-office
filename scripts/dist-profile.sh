#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
# Sourced by the scripts that build what is distributed (bundle-macos.sh, bundle-linux.sh, bundle-flatpak.sh, build-web.sh;
# bundle-windows.ps1 sets the same two variables), before their `cargo build`.
#
# The root Cargo.toml's [profile.release] is the development setting (incremental on: a rebuild after a change is about 40
# percent faster, tasks/doc/reports/2026-11-09-mac-build-timing.md). What is distributed is built as release always was: no
# incremental compilation and Cargo's default LTO (`false`: thin-local, within each crate; set explicitly so that a later change
# of the profile cannot reach it). Environment variables override the profile, so the distribution keeps its settings without a
# second profile (and a second target folder).
# scripts/check-dist-profile.sh checks that every such script sets them before it builds.
export CARGO_PROFILE_RELEASE_INCREMENTAL=false
export CARGO_PROFILE_RELEASE_LTO=false
# What is distributed does not show the lines of the menu design that are not made yet (grey, "(開発中)"): the app reads this at
# compile time (`show_planned` in crates/ibis-office-shell/src/menu_layout.rs; cargo builds the crate again when it changes).
# A development build (no variable) shows them. IBIS_OFFICE_PLANNED=1 / 0 in the environment of the running app overrides either.
export IBIS_OFFICE_DIST=1
# GitHub #357: what is distributed for macOS (and Linux) has its symbol table dropped (`symbols`: the local and debug symbols; the executable's size drops by a fifth,
# the machine code is the same). The caller can override it from the environment (`CARGO_PROFILE_RELEASE_STRIP=none` for a distribution build of a debug build). The
# everyday builds (`bundle-macos.sh --quick`) and the Web build (wasm-bindgen reads the custom sections) unset it: they are not stripped. The symbols for reading a crash
# are kept apart by bundle-macos.sh --release (a .dSYM, in work/dsym/<version>/; not in the repository, not in what is distributed).
export CARGO_PROFILE_RELEASE_STRIP="${CARGO_PROFILE_RELEASE_STRIP:-symbols}"
