# Build PDBacklight.kext without Xcode or Apple code signing.
#
# On Linux, set KERNEL_INCLUDE to a Kernel.framework Headers tree, for example
# acidanthera/MacKernelSDK's Headers directory.  On macOS with command line
# tools installed the default Kernel.framework path is used.

KEXT_NAME   := PDBacklight
BUNDLE      := $(KEXT_NAME).kext
ARCH        := x86_64

# Command-line overrides still win over these assignments.
CXX         := clang++
LD          := ld64.lld
PYTHON      := python3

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

ifneq ($(MAKECMDGOALS),test)
ifneq ($(MAKECMDGOALS),clean)
ifeq ($(KERNEL_INCLUDE),)
$(error Set KERNEL_INCLUDE to Kernel.framework/Headers or MacKernelSDK/Headers)
endif
endif
endif

CXXFLAGS    := -arch $(ARCH) -target x86_64-apple-darwin \
               -mmacosx-version-min=10.13 \
               -fno-exceptions -fno-rtti -fapple-kext \
               -fno-use-cxa-atexit -fno-c++-static-destructors \
               -fno-register-global-dtors-with-atexit -fno-stack-protector \
               -O2 -Wall -Wextra \
               -nostdinc -nostdinc++ -isystem $(KERNEL_INCLUDE) \
               -I. \
               -DKERNEL -DKERNEL_PRIVATE -DAPPLE -DNeXT

LDFLAGS     := -arch $(ARCH) -platform_version macos 10.13 10.13 \
               -bundle -kext -undefined dynamic_lookup

OBJS        := PDBacklight.o PDBacklightUserClient.o kmod_info.o
BIN         := $(BUNDLE)/Contents/MacOS/$(KEXT_NAME)
KEXT_INSTALL_DIR ?= /System/Library/Extensions

.PHONY: all bundle test clean check install

all: bundle

$(BUNDLE)/Contents/Info.plist: Info.plist
	mkdir -p $(BUNDLE)/Contents/MacOS
	cp -f Info.plist $@

$(BIN): $(OBJS) $(BUNDLE)/Contents/Info.plist
	$(LD) $(LDFLAGS) -o $@ $(OBJS)
	$(PYTHON) patch_macho.py $@

bundle: $(BIN)

PDBacklight.o: PDBacklight.cpp PDBacklight.h PDBacklightLevels.h PDBacklightUserClient.h compat/IOACPIPlatformDevice.h compat/uacpi.h
	$(CXX) $(CXXFLAGS) -c $< -o $@

PDBacklightUserClient.o: PDBacklightUserClient.cpp PDBacklightUserClient.h PDBacklight.h PDBacklightLevels.h
	$(CXX) $(CXXFLAGS) -c $< -o $@

kmod_info.o: kmod_info.c
	clang -arch $(ARCH) -target x86_64-apple-darwin \
	       -mmacosx-version-min=10.13 -O2 -Wall -Wextra \
	       -nostdinc -isystem $(KERNEL_INCLUDE) \
	       -DKERNEL -DKERNEL_PRIVATE -DAPPLE -DNeXT -c $< -o $@

test: tests/test_levels.cpp PDBacklightLevels.h
	clang++ -std=c++17 -O2 -Wall -Wextra -Werror -I. tests/test_levels.cpp -o test_levels
	./test_levels

check: bundle
	$(PYTHON) -c 'import plistlib; plistlib.load(open("$(BUNDLE)/Contents/Info.plist", "rb"))'
	llvm-otool -hv $(BIN)
	llvm-otool -L $(BIN)
	llvm-nm -u $(BIN) | grep -E '(_malloc$$|_free$$|_Znwm$$|_ZdlPv$$)' && exit 1 || true
	@echo "PDBacklight.kext checks passed"

install: bundle
	mkdir -p "$(DESTDIR)$(KEXT_INSTALL_DIR)"
	rm -rf "$(DESTDIR)$(KEXT_INSTALL_DIR)/$(BUNDLE)"
	cp -R "$(BUNDLE)" "$(DESTDIR)$(KEXT_INSTALL_DIR)/$(BUNDLE)"

clean:
	rm -rf $(BUNDLE) *.o test_levels
