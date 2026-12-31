# Cross-compile pd-brightness for PureDarwin x86_64 using the checked-in SDK
# stub libraries (run scripts/setup_darwin_sdk.sh first).

DARWIN_SDK ?= /tmp/apple-sdk
FRAMEWORKS := $(DARWIN_SDK)/System/Library/Frameworks
SYSTEM_LIB := $(FRAMEWORKS)/System.framework
CC         := clang
LD         := ld64.lld

prefix ?= /usr
bindir ?= $(prefix)/bin
DESTDIR ?=

CFLAGS  := -target x86_64-apple-darwin -mmacosx-version-min=10.13 \
           -O2 -Wall -Wextra -Werror -fno-stack-protector -nostdinc
LDFLAGS := -arch x86_64 -platform_version macos 10.13 10.13 \
           -F$(FRAMEWORKS) -L$(SYSTEM_LIB)

.PHONY: all clean check install

all: pd-brightness

pd-brightness.o: pd-brightness.c
	$(CC) $(CFLAGS) -c $< -o $@

pd-brightness: pd-brightness.o
	$(LD) $(LDFLAGS) -o $@ $< -framework IOKit -lSystem

check: pd-brightness
	file pd-brightness
	llvm-otool -L pd-brightness
	@echo "pd-brightness checks passed"

install: pd-brightness
	mkdir -p "$(DESTDIR)$(bindir)"
	install -m 0755 pd-brightness "$(DESTDIR)$(bindir)/pd-brightness"

clean:
	rm -f pd-brightness pd-brightness.o
