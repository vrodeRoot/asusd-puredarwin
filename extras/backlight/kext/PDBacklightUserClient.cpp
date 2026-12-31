#include "PDBacklightUserClient.h"

#include <IOKit/IOLib.h>

OSDefineMetaClassAndStructors(PDBacklightUserClient, IOUserClient)

static const IOExternalMethodDispatch sMethods[kPDBacklightMethodCount] = {
    /* 0 GetInfo: no input, scalar out [percent, raw, min, max]. */
    { &PDBacklightUserClient::methodGetInfo, 0, 0, 4, 0 },
    /* 1 SetPercent: scalar in [percent 0..100], scalar out [actual percent]. */
    { &PDBacklightUserClient::methodSetPercent, 1, 0, 1, 0 },
};

static void clearOutputs(IOExternalMethodArguments *arguments, uint32_t max)
{
    if (!arguments || !arguments->scalarOutput) {
        return;
    }
    uint32_t count = arguments->scalarOutputCount;
    if (count > max) {
        count = max;
    }
    for (uint32_t i = 0; i < count; i++) {
        arguments->scalarOutput[i] = 0;
    }
}

bool PDBacklightUserClient::initWithTask(task_t owningTask, void *securityToken,
                                         UInt32 type, OSDictionary *properties)
{
    _driver = nullptr;
    _privileged = false;
    _closing = false;
    _lock = nullptr;
    if (!IOUserClient::initWithTask(owningTask, securityToken, type, properties)) {
        return false;
    }
    _lock = IOLockAlloc();
    if (!_lock) {
        return false;
    }
    IOReturn privRet = IOUserClient::clientHasPrivilege(
        securityToken, kIOClientPrivilegeAdministrator);
    _privileged = (privRet == kIOReturnSuccess);
    return true;
}

bool PDBacklightUserClient::start(IOService *provider)
{
    if (!IOUserClient::start(provider)) {
        return false;
    }
    PDBacklight *driver = OSDynamicCast(PDBacklight, provider);
    if (!driver || !_lock) {
        IOUserClient::stop(provider);
        return false;
    }
    driver->retain();
    IOLockLock(_lock);
    _driver = driver;
    _closing = false;
    IOLockUnlock(_lock);
    return true;
}

void PDBacklightUserClient::detachDriver()
{
    PDBacklight *driver = nullptr;
    if (_lock) {
        IOLockLock(_lock);
        _closing = true;
        driver = _driver;
        _driver = nullptr;
        _privileged = false;
        IOLockUnlock(_lock);
    } else {
        _closing = true;
        driver = _driver;
        _driver = nullptr;
        _privileged = false;
    }
    if (driver) {
        driver->release();
    }
}

void PDBacklightUserClient::stop(IOService *provider)
{
    detachDriver();
    IOUserClient::stop(provider);
}

void PDBacklightUserClient::free()
{
    detachDriver();
    if (_lock) {
        IOLockFree(_lock);
        _lock = nullptr;
    }
    IOUserClient::free();
}

IOReturn PDBacklightUserClient::clientClose()
{
    detachDriver();
    return kIOReturnSuccess;
}

IOReturn PDBacklightUserClient::externalMethod(UInt32 selector,
                                               IOExternalMethodArguments *arguments,
                                               IOExternalMethodDispatch *dispatch,
                                               OSObject *target, void *reference)
{
    (void)dispatch;
    (void)target;
    (void)reference;

    if (!arguments) {
        return kIOReturnBadArgument;
    }
    uint32_t maxOutputs = 0;
    if (selector == kPDBacklightMethodGetInfo) {
        maxOutputs = 4;
    } else if (selector == kPDBacklightMethodSetPercent) {
        maxOutputs = 1;
    }
    clearOutputs(arguments, maxOutputs);

    if (!_lock) {
        return kIOReturnNotReady;
    }
    if (isInactive()) {
        return kIOReturnNotReady;
    }
    IOLockLock(_lock);
    bool closing = _closing;
    bool privileged = _privileged;
    IOLockUnlock(_lock);
    if (closing) {
        return kIOReturnNotReady;
    }
    if (selector >= kPDBacklightMethodCount) {
        return kIOReturnBadArgument;
    }
    if (selector == kPDBacklightMethodSetPercent && !privileged) {
        return kIOReturnNotPrivileged;
    }
    return IOUserClient::externalMethod(
        selector, arguments, (IOExternalMethodDispatch *)&sMethods[selector],
        this, nullptr);
}

PDBacklight *PDBacklightUserClient::retainDriver(PDBacklightUserClient *uc)
{
    if (!uc || !uc->_lock) {
        return nullptr;
    }
    PDBacklight *driver = nullptr;
    IOLockLock(uc->_lock);
    if (!uc->_closing && uc->_driver) {
        driver = uc->_driver;
        driver->retain();
    }
    IOLockUnlock(uc->_lock);
    return driver;
}

IOReturn PDBacklightUserClient::methodGetInfo(OSObject *target, void *reference,
                                              IOExternalMethodArguments *arguments)
{
    (void)reference;
    clearOutputs(arguments, 4);
    PDBacklightUserClient *uc = OSDynamicCast(PDBacklightUserClient, target);
    if (!uc) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 0 ||
        arguments->scalarOutputCount != 4 || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    PDBacklight *driver = retainDriver(uc);
    if (!driver) {
        return kIOReturnNotReady;
    }
    uint32_t percent = 0;
    uint32_t raw = 0;
    uint32_t min = 0;
    uint32_t max = 0;
    IOReturn ret = driver->getInfo(&percent, &raw, &min, &max);
    driver->release();
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = percent;
        arguments->scalarOutput[1] = raw;
        arguments->scalarOutput[2] = min;
        arguments->scalarOutput[3] = max;
    }
    return ret;
}

IOReturn PDBacklightUserClient::methodSetPercent(OSObject *target, void *reference,
                                                 IOExternalMethodArguments *arguments)
{
    (void)reference;
    clearOutputs(arguments, 1);
    PDBacklightUserClient *uc = OSDynamicCast(PDBacklightUserClient, target);
    if (!uc) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 1 ||
        !arguments->scalarInput || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    if (!uc->_privileged) {
        return kIOReturnNotPrivileged;
    }
    uint32_t percent = (uint32_t)arguments->scalarInput[0];
    if (percent > 100) {
        return kIOReturnBadArgument;
    }
    PDBacklight *driver = retainDriver(uc);
    if (!driver) {
        return kIOReturnNotReady;
    }
    uint32_t actual = 0;
    IOReturn ret = driver->setPercent(percent, &actual);
    driver->release();
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = actual;
    }
    return ret;
}
