#ifndef PDBACKLIGHT_H
#define PDBACKLIGHT_H

#include <IOKit/IOService.h>
#include <IOKit/IOLocks.h>
#include <libkern/c++/OSObject.h>

#if defined(__has_include)
#if __has_include(<IOKit/acpi/IOACPIPlatformDevice.h>)
#include <IOKit/acpi/IOACPIPlatformDevice.h>
#elif __has_include(<IOKit/IOACPIPlatformDevice.h>)
#include <IOKit/IOACPIPlatformDevice.h>
#else
#include "compat/IOACPIPlatformDevice.h"
#endif
#else
#include <IOKit/acpi/IOACPIPlatformDevice.h>
#endif

#include "PDBacklightLevels.h"

class PDBacklightUserClient;
class IOTimerEventSource;

/*
 * Optional ACPI backlight driver.
 *
 * It binds an IOACPIPlatformDevice that exposes _BCL/_BCM/_BQC, or falls back
 * to the uACPI namespace on PureDarwin where PDACPIPlatformExpert does not
 * publish IOACPIPlatformDevice nodes.  It never uses AppleBacklightDisplay.
 */
class PDBacklight : public IOService {
    OSDeclareDefaultStructors(PDBacklight)

public:
    virtual bool init(OSDictionary *dictionary = 0) APPLE_KEXT_OVERRIDE;
    virtual void free() APPLE_KEXT_OVERRIDE;
    virtual IOService *probe(IOService *provider, SInt32 *score) APPLE_KEXT_OVERRIDE;
    virtual bool start(IOService *provider) APPLE_KEXT_OVERRIDE;
    virtual void stop(IOService *provider) APPLE_KEXT_OVERRIDE;
    virtual IOReturn newUserClient(task_t owningTask, void *securityID,
                                   UInt32 type, OSDictionary *properties,
                                   IOUserClient **handler) APPLE_KEXT_OVERRIDE;

    IOReturn getInfo(uint32_t *outPercent, uint32_t *outRaw,
                     uint32_t *outMin, uint32_t *outMax);
    IOReturn setPercent(uint32_t percent, uint32_t *outActualPercent);

private:
    enum UacpiLookupResult {
        kUacpiFound = 0,
        kUacpiNotFound = 1,
        kUacpiNotReady = 2,
    };

    bool probeACPIDevice(IOService *provider);
    bool loadLevelsACPIDevice(IOACPIPlatformDevice *dev,
                              pdbacklight::LevelTable *out);
    bool readCurrentACPIDevice(IOACPIPlatformDevice *dev, uint32_t *out);
    IOReturn writeRawACPIDevice(IOACPIPlatformDevice *dev, uint32_t level);

    UacpiLookupResult lookupUACPI(pdbacklight::LevelTable *out,
                                  void **outNode);

    bool readCurrentLocked(uint32_t *out);
    IOReturn writeRawLocked(uint32_t level);
    void logReady(const char *backend);

    static void timerFired(OSObject *owner, IOTimerEventSource *sender);
    void deferredStartTimerFired(IOTimerEventSource *sender);
    void stopDeferredStartTimer();

    IOACPIPlatformDevice *_provider;
    IOService *_expert;
    void *_acpiNode;
    IOLock *_lock;
    IOTimerEventSource *_deferredTimer;
    uint32_t _deferredRetries;
    bool _stopping;
    pdbacklight::LevelTable _levels;
};

#endif /* PDBACKLIGHT_H */
