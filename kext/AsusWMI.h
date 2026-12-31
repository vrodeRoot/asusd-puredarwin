#ifndef ASUSWMI_H
#define ASUSWMI_H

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

class AsusWMIUserClient;
class IOTimerEventSource;

/*
 * Driver for the ASUS ACPI/WMI device (PNP0C14/ASUS010, _UID "ATK").
 *
 * The public surface is intentionally scalar-only so that the userspace
 * contract in rog-platform/src/backend.rs stays simple and auditable.
 */
class AsusWMI : public IOService {
    OSDeclareDefaultStructors(AsusWMI)

public:
    virtual bool init(OSDictionary *dictionary = 0) APPLE_KEXT_OVERRIDE;
    virtual void free() APPLE_KEXT_OVERRIDE;
    virtual IOService *probe(IOService *provider, SInt32 *score) APPLE_KEXT_OVERRIDE;
    virtual bool start(IOService *provider) APPLE_KEXT_OVERRIDE;
    bool completeStart();
    virtual void stop(IOService *provider) APPLE_KEXT_OVERRIDE;
    virtual IOReturn message(UInt32 type, IOService *provider,
                             void *argument) APPLE_KEXT_OVERRIDE;
    virtual IOReturn newUserClient(task_t owningTask, void *securityID,
                                   UInt32 type, OSDictionary *properties,
                                   IOUserClient **handler) APPLE_KEXT_OVERRIDE;

    /* Called by AsusWMIUserClient on start/close. */
    bool setUserClient(AsusWMIUserClient *uc);
    void clearUserClient(AsusWMIUserClient *uc);

    /*
     * Raw WMI transport. Validates the method, DevID whitelist and value
     * ranges before issuing the ACPI call.
     */
    IOReturn callWMNB(uint32_t method_id, uint32_t dev_id, uint32_t param,
                      uint32_t *out_result);

    /* Higher-level operations used by the user client. */
    IOReturn getStatus(uint32_t dev_id, uint32_t *out_status);
    IOReturn setChargeLimit(uint32_t limit);
    IOReturn profileGet(uint32_t *out_profile);
    IOReturn profileSet(uint32_t profile);
    IOReturn setKbdBacklight(uint32_t level);
    IOReturn setDev(uint32_t dev_id, uint32_t value);
    IOReturn sensorsRead(uint32_t sensor_id, uint32_t *out_value);

private:
    IOReturn callWMNBLocked(uint32_t method_id, uint32_t dev_id, uint32_t param,
                            uint32_t *out_result);
    IOReturn callWMNBUACPI(uint32_t method_id, uint32_t dev_id, uint32_t param,
                           uint32_t *out_result);
    bool probeUACPI();
    bool probeACPIDevice(IOService *provider);
    IOReturn detectDstsMethod();
    void detectProfileDevId();
    void logDstsDiagnostics();
    IOReturn readSensorDev(uint32_t dev_id, uint32_t *out_value);
    IOReturn convertSensor(uint32_t sensor_id, uint32_t raw, uint32_t *out_value);
    static void timerFired(OSObject *owner, IOTimerEventSource *sender);
    void deferredStartTimerFired(IOTimerEventSource *sender);
    void stopDeferredStartTimer();

    IOACPIPlatformDevice *_provider;
    IOService *_expert;
    void *_acpiNode;
    AsusWMIUserClient *_userClient;
    IOLock *_lock;
    IOTimerEventSource *_deferredTimer;
    uint32_t _dstsMethodId;
    uint32_t _profileDevId;
    uint32_t _deferredRetries;
    bool _profileSupported;
    bool _stopping;
};

#endif /* ASUSWMI_H */
