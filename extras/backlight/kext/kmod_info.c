/*
 * Minimal kmod metadata for PDBacklight.kext.
 *
 * Apple's kext build normally generates this from Info.plist.  We build with
 * clang and ld64.lld, so define the structure and the small module entry
 * points here instead of linking libkmod.a.  OSKext::start calls
 * OSRuntimeInitializeCPP itself on x86_64 before invoking start_addr.
 */
#include <mach/kmod.h>
#include <libkern/OSKextLib.h>

extern kmod_info_t kmod_info;

__private_extern__ kern_return_t
_start(kmod_info_t *ki, void *data)
{
    (void)ki;
    (void)data;
    return KERN_SUCCESS;
}

__private_extern__ kern_return_t
_stop(kmod_info_t *ki, void *data)
{
    (void)ki;
    (void)data;
    return KERN_SUCCESS;
}

__private_extern__ const char *
OSKextGetCurrentIdentifier(void)
{
    return kmod_info.name;
}

__private_extern__ const char *
OSKextGetCurrentVersionString(void)
{
    return kmod_info.version;
}

__private_extern__ OSKextLoadTag
OSKextGetCurrentLoadTag(void)
{
    return (OSKextLoadTag)kmod_info.id;
}

kmod_info_t kmod_info = {
    0,
    KMOD_INFO_VERSION,
    (uint32_t)-1,
    "org.asuslinux.PDBacklight",
    "1.0.0",
    -1,
    0,
    0,
    0,
    0,
    _start,
    _stop,
};
