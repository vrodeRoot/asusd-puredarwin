#include "AsusWMIUserClient.h"
#include "AsusWMIIds.h"

#include <IOKit/IOLib.h>
#include <IOKit/IOKitKeys.h>

OSDefineMetaClassAndStructors(AsusWMIUserClient, IOUserClient)

static const IOExternalMethodDispatch sMethods[kAsusWMIMethodCount] = {
    /* 0 GetStatus: scalar in [dev_id], scalar out [status]. */
    { &AsusWMIUserClient::methodGetStatus, 1, 0, 1, 0 },
    /* 1 SetChargeLimit: scalar in [limit], no output. */
    { &AsusWMIUserClient::methodSetChargeLimit, 1, 0, 0, 0 },
    /* 2 PopHotkeyEvent: no input, scalar out [code]. */
    { &AsusWMIUserClient::methodPopHotkeyEvent, 0, 0, 1, 0 },
    /* 3 ProfileGet: no input, scalar out [profile]. */
    { &AsusWMIUserClient::methodProfileGet, 0, 0, 1, 0 },
    /* 4 ProfileSet: scalar in [profile], no output. */
    { &AsusWMIUserClient::methodProfileSet, 1, 0, 0, 0 },
    /* 5 SensorsRead: scalar in [sensor_id], scalar out [value]. */
    { &AsusWMIUserClient::methodSensorsRead, 1, 0, 1, 0 },
    /* 6 SetKbdBacklight: scalar in [level 0..3], no output. */
    { &AsusWMIUserClient::methodSetKbdBacklight, 1, 0, 0, 0 },
    /* 7 SetDev: scalar in [dev_id, value], no output. */
    { &AsusWMIUserClient::methodSetDev, 2, 0, 0, 0 },
};

bool AsusWMIUserClient::initWithTask(task_t owningTask, void *securityToken,
                                     UInt32 type, OSDictionary *properties)
{
    if (!IOUserClient::initWithTask(owningTask, securityToken, type, properties)) {
        return false;
    }
    _driver = nullptr;
    _privileged = false;
    _head = 0;
    _tail = 0;
    _dropped = 0;
    _lock = IOLockAlloc();
    _notifyPort = MACH_PORT_NULL;
    _dataQueue = IOSharedDataQueue::withCapacity(64 * (UInt32)sizeof(uint32_t));
    if (!_lock) {
        return false;
    }
    IOReturn privRet = IOUserClient::clientHasPrivilege(
        securityToken, kIOClientPrivilegeAdministrator);
    _privileged = (privRet == kIOReturnSuccess);
    return true;
}

bool AsusWMIUserClient::start(IOService *provider)
{
    if (!IOUserClient::start(provider)) {
        return false;
    }
    _driver = OSDynamicCast(AsusWMI, provider);
    if (!_driver) {
        IOUserClient::stop(provider);
        return false;
    }
    _driver->setUserClient(this);
    return true;
}

void AsusWMIUserClient::stop(IOService *provider)
{
    // Detach from the driver before freeing state so no in-flight hotkey
    // notification can touch this client after stop() begins.
    if (_driver) {
        _driver->clearUserClient(this);
        _driver = nullptr;
    }
    if (_lock) {
        IOLockLock(_lock);
        if (_notifyPort != MACH_PORT_NULL) {
            IOUserClient::releaseNotificationPort(_notifyPort);
            _notifyPort = MACH_PORT_NULL;
        }
        IOSharedDataQueue *queue = _dataQueue;
        _dataQueue = nullptr;
        IOLockUnlock(_lock);
        if (queue) {
            queue->release();
        }
        IOLockFree(_lock);
        _lock = nullptr;
    } else {
        if (_dataQueue) {
            _dataQueue->release();
            _dataQueue = nullptr;
        }
        _notifyPort = MACH_PORT_NULL;
    }
    _privileged = false;
    IOUserClient::stop(provider);
}

void AsusWMIUserClient::free()
{
    if (_driver) {
        _driver->clearUserClient(this);
        _driver = nullptr;
    }
    if (_lock) {
        IOLockLock(_lock);
        if (_notifyPort != MACH_PORT_NULL) {
            IOUserClient::releaseNotificationPort(_notifyPort);
            _notifyPort = MACH_PORT_NULL;
        }
        IOSharedDataQueue *queue = _dataQueue;
        _dataQueue = nullptr;
        IOLockUnlock(_lock);
        if (queue) {
            queue->release();
        }
        IOLockFree(_lock);
        _lock = nullptr;
    } else {
        if (_dataQueue) {
            _dataQueue->release();
            _dataQueue = nullptr;
        }
        _notifyPort = MACH_PORT_NULL;
    }
    _privileged = false;
    IOUserClient::free();
}

IOReturn AsusWMIUserClient::clientClose()
{
    if (_driver) {
        _driver->clearUserClient(this);
        _driver = nullptr;
    }
    _privileged = false;
    return kIOReturnSuccess;
}

IOReturn AsusWMIUserClient::externalMethod(UInt32 selector,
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
    if (!_privileged) {
        return kIOReturnNotPrivileged;
    }
    if (selector >= kAsusWMIMethodCount) {
        return kIOReturnBadArgument;
    }
    return IOUserClient::externalMethod(
        selector, arguments, (IOExternalMethodDispatch *)&sMethods[selector],
        this, nullptr);
}

IOReturn AsusWMIUserClient::registerNotificationPort(mach_port_t port,
                                                     UInt32 type,
                                                     io_user_reference_t refCon)
{
    (void)refCon;
    if (!_lock || type != 0) {
        return kIOReturnUnsupported;
    }
    IOLockLock(_lock);
    if (_notifyPort != MACH_PORT_NULL && _notifyPort != port) {
        IOUserClient::releaseNotificationPort(_notifyPort);
    }
    _notifyPort = port;
    if (_dataQueue) {
        _dataQueue->setNotificationPort(port);
    }
    IOLockUnlock(_lock);
    return kIOReturnSuccess;
}

IOReturn AsusWMIUserClient::clientMemoryForType(UInt32 type,
                                                IOOptionBits *options,
                                                IOMemoryDescriptor **memory)
{
    if (!memory || !options) {
        return kIOReturnBadArgument;
    }
    if (type != 0 || !_lock) {
        return kIOReturnUnsupported;
    }
    IOLockLock(_lock);
    if (!_dataQueue) {
        IOLockUnlock(_lock);
        return kIOReturnUnsupported;
    }
    *memory = _dataQueue->getMemoryDescriptor();
    *options = 0;
    IOLockUnlock(_lock);
    return *memory ? kIOReturnSuccess : kIOReturnNoMemory;
}

void AsusWMIUserClient::pushHotkeyEvent(uint32_t code)
{
    if (!_lock) {
        return;
    }
    IOLockLock(_lock);
    uint32_t next = (_head + 1) % kQueueSize;
    if (next != _tail) {
        _queue[_head] = code;
        _head = next;
    } else {
        _dropped++;
    }
    if (_dataQueue) {
        /* Enqueue wakes the registered notification port. */
        _dataQueue->enqueue(&code, (UInt32)sizeof(code));
    }
    IOLockUnlock(_lock);
}

IOReturn AsusWMIUserClient::popHotkeyEvent(uint32_t *out_code)
{
    if (!_lock || !out_code) {
        return kIOReturnNotReady;
    }
    IOLockLock(_lock);
    if (_head == _tail) {
        IOLockUnlock(_lock);
        return kIOReturnTimeout;
    }
    uint32_t code = _queue[_tail];
    _tail = (_tail + 1) % kQueueSize;
    IOLockUnlock(_lock);
    *out_code = code;
    return kIOReturnSuccess;
}

IOReturn AsusWMIUserClient::methodGetStatus(OSObject *target, void *reference,
                                            IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 1 ||
        !arguments->scalarInput || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    uint32_t devId = (uint32_t)arguments->scalarInput[0];
    uint32_t status = 0;
    IOReturn ret = uc->_driver->getStatus(devId, &status);
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = status;
    }
    return ret;
}

IOReturn AsusWMIUserClient::methodSetChargeLimit(OSObject *target, void *reference,
                                                 IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 0 ||
        !arguments->scalarInput) {
        return kIOReturnBadArgument;
    }
    uint32_t limit = (uint32_t)arguments->scalarInput[0];
    /* Hard validation in the kernel: never issue DEVS outside 40..100. */
    if (!asus_wmi_charge_limit_valid(limit)) {
        return kIOReturnBadArgument;
    }
    return uc->_driver->setChargeLimit(limit);
}

IOReturn AsusWMIUserClient::methodPopHotkeyEvent(OSObject *target, void *reference,
                                                 IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 0 ||
        arguments->scalarOutputCount != 1 || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    uint32_t code = 0;
    IOReturn ret = uc->popHotkeyEvent(&code);
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = code;
    }
    return ret;
}

IOReturn AsusWMIUserClient::methodProfileGet(OSObject *target, void *reference,
                                             IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 0 ||
        arguments->scalarOutputCount != 1 || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    uint32_t profile = 0;
    IOReturn ret = uc->_driver->profileGet(&profile);
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = profile;
    }
    return ret;
}

IOReturn AsusWMIUserClient::methodProfileSet(OSObject *target, void *reference,
                                             IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 0 || !arguments->scalarInput) {
        return kIOReturnBadArgument;
    }
    uint32_t profile = (uint32_t)arguments->scalarInput[0];
    if (!asus_wmi_profile_valid(profile)) {
        return kIOReturnBadArgument;
    }
    return uc->_driver->profileSet(profile);
}

IOReturn AsusWMIUserClient::methodSetKbdBacklight(OSObject *target, void *reference,
                                                  IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 0 || !arguments->scalarInput) {
        return kIOReturnBadArgument;
    }
    uint32_t level = (uint32_t)arguments->scalarInput[0];
    if (!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_KBD_BACKLIGHT, level)) {
        return kIOReturnBadArgument;
    }
    return uc->_driver->setKbdBacklight(level);
}

IOReturn AsusWMIUserClient::methodSetDev(OSObject *target, void *reference,
                                         IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 2 ||
        arguments->scalarOutputCount != 0 || !arguments->scalarInput) {
        return kIOReturnBadArgument;
    }
    uint32_t devId = (uint32_t)arguments->scalarInput[0];
    uint32_t value = (uint32_t)arguments->scalarInput[1];
    if (!asus_wmi_dev_allowed(devId) || !asus_wmi_dev_writable(devId) ||
        !asus_wmi_value_valid_for_dev(devId, value)) {
        return kIOReturnBadArgument;
    }
    return uc->_driver->setDev(devId, value);
}

IOReturn AsusWMIUserClient::methodSensorsRead(OSObject *target, void *reference,
                                              IOExternalMethodArguments *arguments)
{
    (void)reference;
    AsusWMIUserClient *uc = OSDynamicCast(AsusWMIUserClient, target);
    if (!uc || !uc->_driver) {
        return kIOReturnNotReady;
    }
    if (!arguments || arguments->scalarInputCount != 1 ||
        arguments->scalarOutputCount != 1 ||
        !arguments->scalarInput || !arguments->scalarOutput) {
        return kIOReturnBadArgument;
    }
    uint32_t sensorId = (uint32_t)arguments->scalarInput[0];
    uint32_t value = 0;
    IOReturn ret = uc->_driver->sensorsRead(sensorId, &value);
    if (ret == kIOReturnSuccess) {
        arguments->scalarOutput[0] = value;
    }
    return ret;
}
