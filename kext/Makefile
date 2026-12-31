# Build AsusWMI.kext without Xcode or Apple code signing.
#
# On Linux, set KERNEL_INCLUDE to a Kernel.framework Headers tree, for example
# acidanthera/MacKernelSDK's Headers directory.  On macOS with command line
# tools installed the default Kernel.framework path is used.

KEXT_NAME   := AsusWMI
BUNDLE      := $(KEXT_NAME).kext
ARCH        := x86_64

# Command-line overrides still win over these assignments.
CXX         := clang++
LD          := ld64.lld
PYTHON      := python3
OBJCOPY     := llvm-objcopy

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

OBJS        := AsusWMI.o AsusWMIUserClient.o kmod_info.o
BIN         := $(BUNDLE)/Contents/MacOS/$(KEXT_NAME)

.PHONY: all bundle test clean check

all: bundle

$(BUNDLE)/Contents/Info.plist: Info.plist
	mkdir -p $(BUNDLE)/Contents/MacOS
	cp -f Info.plist $@

$(BIN): $(OBJS) $(BUNDLE)/Contents/Info.plist
	$(LD) $(LDFLAGS) -o $@ $(OBJS)
	$(PYTHON) patch_macho.py $@

bundle: $(BIN)

AsusWMI.o: AsusWMI.cpp AsusWMI.h AsusWMIIds.h AsusWMIUserClient.h compat/IOACPIPlatformDevice.h compat/uacpi.h
	$(CXX) $(CXXFLAGS) -c $< -o $@

AsusWMIUserClient.o: AsusWMIUserClient.cpp AsusWMIUserClient.h AsusWMI.h AsusWMIIds.h
	$(CXX) $(CXXFLAGS) -c $< -o $@

kmod_info.o: kmod_info.c
	clang -arch $(ARCH) -target x86_64-apple-darwin \
	       -mmacosx-version-min=10.13 -O2 -Wall -Wextra \
	       -nostdinc -isystem $(KERNEL_INCLUDE) \
	       -DKERNEL -DKERNEL_PRIVATE -DAPPLE -DNeXT -c $< -o $@

test: tests/test_ids.cpp AsusWMIIds.h
	$(CXX) -std=c++17 -O2 -Wall -Wextra -I. tests/test_ids.cpp -o test_ids
	./test_ids

check: bundle
	$(PYTHON) -c 'import plistlib; plistlib.load(open("$(BUNDLE)/Contents/Info.plist", "rb"))'
	llvm-otool -hv $(BIN)
	llvm-otool -L $(BIN)
	llvm-nm -u $(BIN) | grep -E '(_malloc$$|_free$$|_Znwm$$|_ZdlPv$$)' && exit 1 || true
	@echo "AsusWMI.kext checks passed"

clean:
	rm -rf $(BUNDLE) *.o test_ids
