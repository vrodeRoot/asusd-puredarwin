#ifndef PDBACKLIGHTUSERCLIENT_H
#define PDBACKLIGHTUSERCLIENT_H

#include <IOKit/IOUserClient.h>
#include <IOKit/IOLib.h>

#include "PDBacklight.h"

/* Selector indices shared with extras/backlight/cli/pd-brightness.c. */
enum {
    kPDBacklightMethodGetInfo = 0,
    kPDBacklightMethodSetPercent = 1,
    kPDBacklightMethodCount = 2
};

class PDBacklightUserClient : public IOUserClient {
    OSDeclareDefaultStructors(PDBacklightUserClient)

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

    static IOReturn methodGetInfo(OSObject *target, void *reference,
                                  IOExternalMethodArguments *arguments);
    static IOReturn methodSetPercent(OSObject *target, void *reference,
                                     IOExternalMethodArguments *arguments);

private:
    static PDBacklight *retainDriver(PDBacklightUserClient *uc);
    void detachDriver();

    PDBacklight *_driver;
    bool _privileged;
    bool _closing;
    IOLock *_lock;
};

#endif /* PDBACKLIGHTUSERCLIENT_H */
