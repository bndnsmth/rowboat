SHELL := /bin/bash
.NOTPARALLEL:
export BLOOD_PKG_CACHE ?= $(CURDIR)/.deps/pkg-cache
MODE ?= --dev
# Size optimization also eliminates unused TLS references left by LLVM
# 23 at -O1, which otherwise break some native GNU ld desktop links.
ifeq ($(ROWBOAT_PORTABLE_LINUX),1)
# The Jammy builder has matching Clang, llvm-ar and LLD. Keep -Os on
# the CLI for streaming throughput; the larger desktop benefits from -Oz.
CLI_MODE ?= --release --opt s --lto full
GUI_MODE ?= --release --opt z --lto full
else ifeq ($(shell uname -s),Darwin)
CLI_MODE ?= --release --opt s
GUI_MODE ?= --release --opt z --lto full
else
CLI_MODE ?= --release --opt s
GUI_MODE ?= $(CLI_MODE)
endif
ifeq ($(ROWBOAT_OFFLINE),1)
FETCH := --offline
endif
ifeq ($(shell uname -s),Linux)
GPU := pkg/ui/wgpu/lib/libwgpu_native.a
endif
ifeq ($(BUNDLED),1)
DRIVERS := bundled
else
DRIVERS := system
endif
INPUTS := .deps/drivers/$(DRIVERS) $(GPU) .deps/upstream

.PHONY: all check test run gui cli release gui-release deps package package-linux package-source
all: cli gui
deps: $(INPUTS)
	blood pkg fetch $(FETCH)

.deps/drivers/$(DRIVERS): scripts/native-deps.sh scripts/bundled-drivers.sh $(wildcard scripts/libpq-*.patch) scripts/download.sh mise.toml package.blood
	bash scripts/native-deps.sh $(DRIVERS)
pkg/ui/wgpu/lib/libwgpu_native.a: scripts/wgpu.sh scripts/download.sh
	bash scripts/wgpu.sh
.deps/upstream: scripts/upstream.sh scripts/download.sh $(wildcard scripts/ui-*.patch)
	bash scripts/upstream.sh

bin:
	mkdir -p bin

gui: $(INPUTS) | bin
	blood build $(MODE) rowboat.main -o bin/rowboat
gui-release: $(INPUTS) | bin
	blood build $(GUI_MODE) rowboat.main -o bin/rowboat-release
cli: $(INPUTS) | bin
	blood build $(CLI_MODE) rowboatctl.main -o bin/rowboatctl
check: $(INPUTS)
	python3 scripts/check-engines-tests.py
	python3 scripts/check-engines.py
	blood check
	blood lint
test: $(INPUTS)
	blood test
run: gui
	bin/rowboat
release:
	$(MAKE) MODE="$(GUI_MODE)" all
package:
	bash scripts/package.sh
package-linux:
	bash scripts/linux-package.sh
package-source:
	python3 scripts/package-source.py
