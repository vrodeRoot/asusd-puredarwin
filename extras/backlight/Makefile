# Optional internal-display backlight module.
#
# This directory is intentionally independent from the main asusctl build.
# It is built only by the explicit root targets `extra-backlight` and
# `install-extra-backlight`.

DARWIN_SDK ?= /tmp/apple-sdk
prefix ?= /usr
bindir ?= $(prefix)/bin
DESTDIR ?=
KEXT_INSTALL_DIR ?= /System/Library/Extensions

# Preferred host/CI SDK, then the usual macOS locations.
ifndef KERNEL_INCLUDE
ifneq ($(wildcard /tmp/opencode/MacKernelSDK/Headers/IOKit/IOService.h),)
KERNEL_INCLUDE := /tmp/opencode/MacKernelSDK/Headers
else ifneq ($(wildcard /System/Library/Frameworks/Kernel.framework/Headers/IOKit/IOService.h),)
KERNEL_INCLUDE := /System/Library/Frameworks/Kernel.framework/Headers
else ifneq ($(wildcard /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk/System/Library/Frameworks/Kernel.framework/Headers/IOKit/IOService.h),)
KERNEL_INCLUDE := /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk/System/Library/Frameworks/Kernel.framework/Headers
endif
endif

.PHONY: all kext cli test check clean install

all: kext cli

kext:
	$(MAKE) -C kext KERNEL_INCLUDE="$(KERNEL_INCLUDE)"

cli:
	$(MAKE) -C cli DARWIN_SDK="$(DARWIN_SDK)" prefix="$(prefix)" DESTDIR="$(DESTDIR)"

test:
	$(MAKE) -C kext test

check: all
	$(MAKE) -C kext KERNEL_INCLUDE="$(KERNEL_INCLUDE)" check
	$(MAKE) -C cli DARWIN_SDK="$(DARWIN_SDK)" check

install: all
	$(MAKE) -C kext KERNEL_INCLUDE="$(KERNEL_INCLUDE)" \
		KEXT_INSTALL_DIR="$(KEXT_INSTALL_DIR)" DESTDIR="$(DESTDIR)" install
	$(MAKE) -C cli DARWIN_SDK="$(DARWIN_SDK)" \
		prefix="$(prefix)" DESTDIR="$(DESTDIR)" install

clean:
	$(MAKE) -C kext clean
	$(MAKE) -C cli clean
