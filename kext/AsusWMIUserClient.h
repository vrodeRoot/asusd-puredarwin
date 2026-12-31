#ifndef ASUSWMIUSERCLIENT_H
#define ASUSWMIUSERCLIENT_H

#include <IOKit/IOUserClient.h>
#include <IOKit/IOLib.h>
#include <IOKit/IOSharedDataQueue.h>

#include "AsusWMI.h"

/* Selector indices shared with rog-platform/src/backend.rs. */
enum {
    kAsusWMIMethodGetStatus = 0,
    kAsusWMIMethodSetChargeLimit = 1,
    kAsusWMIMethodPopHotkeyEvent = 2,
    kAsusWMIMethodProfileGet = 3,
    kAsusWMIMethodProfileSet = 4,
    kAsusWMIMethodSensorsRead = 5,
    kAsusWMIMethodSetKbdBacklight = 6,
    kAsusWMIMethodSetDev = 7,
    kAsusWMIMethodCount = 8
};

class AsusWMIUserClient : public IOUserClient {
    OSDeclareDefaultStructors(AsusWMIUserClient)

public:
    virtual bool initWithTask(task_t owningTask, void *securityToken,
                              UInt32 type, OSDictionary *properties) APPLE_KEXT_OVERRIDE;
    virtual bool start(IOService *provider) APPLE_KEXT_OVERRIDE;
    virtual void stop(IOService *provider) APPLE_KEXT_OVERRIDE;
    virtual void free() APPLE_KEXT_OVERRIDE;
    virtual IOReturn clientClose() APPLE_KEXT_OVERRIDE;
    virtual IOReturn externalMethod(UInt32 selector,
                                    IOExternalMethodArguments *arguments,
                                    IOExternalMethodDispatch *dispatch,
                                    OSObject *target, void *reference) APPLE_KEXT_OVERRIDE;
    virtual IOReturn registerNotificationPort(mach_port_t port, UInt32 type,
                                              io_user_reference_t refCon) APPLE_KEXT_OVERRIDE;
    virtual IOReturn clientMemoryForType(UInt32 type, IOOptionBits *options,
                                         IOMemoryDescriptor **memory) APPLE_KEXT_OVERRIDE;

    /* Called by AsusWMI when a hotkey notification arrives. */
    void pushHotkeyEvent(uint32_t code);

    static IOReturn methodGetStatus(OSObject *target, void *reference,
                                    IOExternalMethodArguments *arguments);
    static IOReturn methodSetChargeLimit(OSObject *target, void *reference,
                                         IOExternalMethodArguments *arguments);
    static IOReturn methodPopHotkeyEvent(OSObject *target, void *reference,
                                         IOExternalMethodArguments *arguments);
    static IOReturn methodProfileGet(OSObject *target, void *reference,
                                     IOExternalMethodArguments *arguments);
    static IOReturn methodProfileSet(OSObject *target, void *reference,
                                     IOExternalMethodArguments *arguments);
    static IOReturn methodSensorsRead(OSObject *target, void *reference,
                                      IOExternalMethodArguments *arguments);
    static IOReturn methodSetKbdBacklight(OSObject *target, void *reference,
                                          IOExternalMethodArguments *arguments);
    static IOReturn methodSetDev(OSObject *target, void *reference,
                                 IOExternalMethodArguments *arguments);

private:
    IOReturn popHotkeyEvent(uint32_t *out_code);
    static AsusWMI *retainDriver(AsusWMIUserClient *uc);

    AsusWMI *_driver;
    bool _privileged;
    bool _closing;
    static const int kQueueSize = 64;
    uint32_t _queue[kQueueSize];
    volatile uint32_t _head;
    volatile uint32_t _tail;
    uint32_t _dropped;
    IOLock *_lock;
    mach_port_t _notifyPort;
    IOSharedDataQueue *_dataQueue;
};

#endif /* ASUSWMIUSERCLIENT_H */
