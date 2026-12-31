#include "AsusWMI.h"
#include "AsusWMIIds.h"
#include "AsusWMIUserClient.h"
#include "compat/uacpi.h"

#include <IOKit/IOLib.h>
#include <IOKit/IOTimerEventSource.h>
#include <IOKit/IOWorkLoop.h>
#include <kern/thread.h>
#include <IOKit/IOKitKeys.h>
#include <libkern/c++/OSData.h>
#include <libkern/c++/OSNumber.h>
#include <libkern/c++/OSString.h>

#ifndef kIOACPIMessageDeviceNotification
#define kIOACPIMessageDeviceNotification 0x000000FF
#endif

OSDefineMetaClassAndStructors(AsusWMI, IOService)

static uint32_t read_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

/* DSTS values carry a presence bit and a 16-bit payload (Linux asus-wmi). */
static constexpr uint32_t kDstsPresence = 0x00010000u;
static constexpr uint32_t kDstsValueMask = 0x0000FFFFu;

static bool asus_wmi_value_unsupported(uint32_t value)
{
    return value == ASUS_WMI_UNSUPPORTED_METHOD || value == 0xFFFFFFFFu;
}

/* Map the raw DSTS profile value to Balanced=0, Performance=1, Quiet=2. */
static bool asus_wmi_profile_from_raw(uint32_t dev_id, uint32_t raw, uint32_t *out)
{
    uint32_t v = raw & kDstsValueMask;
    if (dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO) {
        switch (v) {
        case 0: v = ASUS_WMI_PROFILE_BALANCED; break;   /* default */
        case 1: v = ASUS_WMI_PROFILE_QUIET; break;      /* silent */
        case 2: v = ASUS_WMI_PROFILE_PERFORMANCE; break; /* overboost */
        default: return false;
        }
    }
    if (v >= ASUS_WMI_PROFILE_COUNT) {
        return false;
    }
    *out = v;
    return true;
}

static uint32_t asus_wmi_profile_to_raw(uint32_t dev_id, uint32_t profile)
{
    if (dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO) {
        switch (profile) {
        case ASUS_WMI_PROFILE_BALANCED: return 0;
        case ASUS_WMI_PROFILE_PERFORMANCE: return 2;
        case ASUS_WMI_PROFILE_QUIET: return 1;
        default: return profile;
        }
    }
    return profile;
}

bool AsusWMI::init(OSDictionary *dictionary)
{
    if (!IOService::init(dictionary)) {
        return false;
    }
    _provider = nullptr;
    _expert = nullptr;
    _acpiNode = nullptr;
    _userClient = nullptr;
    _lock = IOLockAlloc();
    _deferredTimer = nullptr;
    _dstsMethodId = ASUS_WMI_METHODID_DSTS;
    _profileDevId = 0;
    _deferredRetries = 0;
    _profileSupported = false;
    _stopping = false;
    if (!_lock) {
        return false;
    }
    return true;
}

void AsusWMI::free()
{
    stopDeferredStartTimer();
    _stopping = true;
    if (_provider) {
        _provider->release();
        _provider = nullptr;
    }
    if (_expert) {
        _expert->release();
        _expert = nullptr;
    }
    _acpiNode = nullptr;
    if (_lock) {
        IOLockFree(_lock);
        _lock = nullptr;
    }
    _userClient = nullptr;
    IOService::free();
}

struct AsusWMIUacpiMatch {
    uacpi_namespace_node *preferred;
};

static bool asus_wmi_uid_equals(uacpi_id_string *id, const char *want)
{
    if (!id || !id->value || id->size == 0) {
        return false;
    }
    /* Never read past the buffer reported by uACPI. */
    for (uint32_t i = 0; i < id->size; i++) {
        char a = id->value[i];
        if (a != want[i]) {
            return false;
        }
        if (a == 0) {
            return true;
        }
    }
    return false;
}

static uacpi_iteration_decision asus_wmi_uacpi_found(
    void *user, uacpi_namespace_node *node, uint32_t)
{
    AsusWMIUacpiMatch *match = (AsusWMIUacpiMatch *)user;

    uacpi_id_string *uid = nullptr;
    if (uacpi_eval_uid(node, &uid) == 0 && uid) {
        bool wanted = asus_wmi_uid_equals(uid, "ATK") ||
                      asus_wmi_uid_equals(uid, "ASUSWMI");
        uacpi_free_id_string(uid);
        if (wanted) {
            match->preferred = node;
            return UACPI_ITERATION_DECISION_BREAK;
        }
    }
    return UACPI_ITERATION_DECISION_CONTINUE;
}

bool AsusWMI::probeACPIDevice(IOService *provider)
{
    IOACPIPlatformDevice *dev = OSDynamicCast(IOACPIPlatformDevice, provider);
    if (!dev) {
        return false;
    }

    /* Strict match: accept only the ASUS WMI _UID (ATK or ASUSWMI). */
    bool match = false;
    OSObject *uidObj = nullptr;
    IOReturn uidRet = dev->evaluateObject("_UID", &uidObj);
    if (uidRet == kIOReturnSuccess && uidObj) {
        OSString *uid = OSDynamicCast(OSString, uidObj);
        if (uid && (uid->isEqualTo("ATK") || uid->isEqualTo("ASUSWMI"))) {
            match = true;
        }
        OSSafeReleaseNULL(uidObj);
    }
    return match;
}

bool AsusWMI::probeUACPI()
{
    static const char *const hids[] = { "PNP0C14", "ASUS010", nullptr };
    AsusWMIUacpiMatch match = { nullptr };

    uacpi_namespace_node *root = uacpi_namespace_root();
    if (!root) {
        return false;
    }
    if (uacpi_find_devices_at(root, hids,
                              asus_wmi_uacpi_found, &match) != 0) {
        return false;
    }
    if (match.preferred) {
        if (_lock) {
            IOLockLock(_lock);
        }
        if (!_stopping) {
            _acpiNode = match.preferred;
        }
        if (_lock) {
            IOLockUnlock(_lock);
        }
    }
    return match.preferred != nullptr;
}

IOService *AsusWMI::probe(IOService *provider, SInt32 *score)
{
    if (!provider) {
        return nullptr;
    }
    bool match = false;
    if (provider->metaCast("IOACPIPlatformDevice")) {
        match = probeACPIDevice(provider);
    } else if (provider->metaCast("IOACPIPlatformExpert") ||
               provider->metaCast("PDACPIPlatformExpert")) {
        /*
         * PureDarwin's PDACPIPlatform.kext keeps the ACPI namespace in uACPI
         * and does not publish IOACPIPlatformDevice nodes.  Its probe runs
         * before the platform expert initializes the namespace, so the uACPI
         * lookup runs in start()/the deferred timer once the provider started.
         */
        match = true;
    }

    if (!match) {
        return nullptr;
    }
    return IOService::probe(provider, score);
}

IOReturn AsusWMI::callWMNBUACPI(uint32_t method_id, uint32_t dev_id,
                                uint32_t param, uint32_t *out_result)
{
    uint8_t buffer[20];
    for (unsigned int i = 0; i < sizeof(buffer); i++) {
        buffer[i] = 0;
    }
    buffer[0] = (uint8_t)(dev_id & 0xFF);
    buffer[1] = (uint8_t)((dev_id >> 8) & 0xFF);
    buffer[2] = (uint8_t)((dev_id >> 16) & 0xFF);
    buffer[3] = (uint8_t)((dev_id >> 24) & 0xFF);
    buffer[4] = (uint8_t)(param & 0xFF);
    buffer[5] = (uint8_t)((param >> 8) & 0xFF);
    buffer[6] = (uint8_t)((param >> 16) & 0xFF);
    buffer[7] = (uint8_t)((param >> 24) & 0xFF);

    uacpi_data_view view;
    view.const_bytes = buffer;
    view.length = sizeof(buffer);

    uacpi_object *arg0 = uacpi_object_create_integer(0);
    uacpi_object *arg1 = uacpi_object_create_integer((uacpi_u64)method_id);
    uacpi_object *arg2 = uacpi_object_create_buffer(view);
    if (!arg0 || !arg1 || !arg2) {
        if (arg0) uacpi_object_unref(arg0);
        if (arg1) uacpi_object_unref(arg1);
        if (arg2) uacpi_object_unref(arg2);
        return kIOReturnNoMemory;
    }

    uacpi_object *objects[3] = { arg0, arg1, arg2 };
    uacpi_object_array args = { objects, 3 };
    uacpi_u64 value = 0;
    int status = uacpi_eval_integer((uacpi_namespace_node *)_acpiNode,
                                    "WMNB", &args, &value);

    uacpi_object_unref(arg0);
    uacpi_object_unref(arg1);
    uacpi_object_unref(arg2);

    if (status != 0) {
        return kIOReturnUnsupported;
    }
    if (asus_wmi_value_unsupported((uint32_t)value)) {
        return kIOReturnUnsupported;
    }
    if (out_result) {
        *out_result = (uint32_t)value;
    }
    return kIOReturnSuccess;
}

IOReturn AsusWMI::callWMNBLocked(uint32_t method_id, uint32_t dev_id,
                                 uint32_t param, uint32_t *out_result)
{
    if (!_provider && !_acpiNode) {
        return kIOReturnNotReady;
    }
    if (!asus_wmi_method_allowed(method_id)) {
        return kIOReturnBadArgument;
    }
    if (method_id == ASUS_WMI_METHODID_INIT) {
        if (dev_id != 0 || param != 0) {
            return kIOReturnBadArgument;
        }
    } else {
        if (!asus_wmi_dev_allowed(dev_id)) {
            return kIOReturnBadArgument;
        }
        if (method_id == ASUS_WMI_METHODID_DEVS) {
            if (!asus_wmi_dev_writable(dev_id) ||
                !asus_wmi_value_valid_for_dev(dev_id, param)) {
                return kIOReturnBadArgument;
            }
        }
    }

    if (_acpiNode) {
        return callWMNBUACPI(method_id, dev_id, param, out_result);
    }

    OSNumber *arg0 = OSNumber::withNumber((uint64_t)0, 32);
    OSNumber *arg1 = OSNumber::withNumber((uint64_t)method_id, 32);

    uint8_t buffer[20];
    for (unsigned int i = 0; i < sizeof(buffer); i++) {
        buffer[i] = 0;
    }
    buffer[0] = (uint8_t)(dev_id & 0xFF);
    buffer[1] = (uint8_t)((dev_id >> 8) & 0xFF);
    buffer[2] = (uint8_t)((dev_id >> 16) & 0xFF);
    buffer[3] = (uint8_t)((dev_id >> 24) & 0xFF);
    buffer[4] = (uint8_t)(param & 0xFF);
    buffer[5] = (uint8_t)((param >> 8) & 0xFF);
    buffer[6] = (uint8_t)((param >> 16) & 0xFF);
    buffer[7] = (uint8_t)((param >> 24) & 0xFF);
    OSData *arg2 = OSData::withBytes(buffer, sizeof(buffer));

    if (!arg0 || !arg1 || !arg2) {
        OSSafeReleaseNULL(arg0);
        OSSafeReleaseNULL(arg1);
        OSSafeReleaseNULL(arg2);
        return kIOReturnNoMemory;
    }

    OSObject *params[3] = { arg0, arg1, arg2 };
    OSObject *result = nullptr;
    IOReturn ret = _provider->evaluateObject("WMNB", &result, params, 3);

    OSSafeReleaseNULL(arg0);
    OSSafeReleaseNULL(arg1);
    OSSafeReleaseNULL(arg2);

    if (ret != kIOReturnSuccess) {
        OSSafeReleaseNULL(result);
        return ret;
    }
    if (!result) {
        return kIOReturnUnsupported;
    }

    uint32_t value = 0;
    bool haveValue = false;
    OSNumber *num = OSDynamicCast(OSNumber, result);
    if (num) {
        value = num->unsigned32BitValue();
        haveValue = true;
    } else {
        OSData *data = OSDynamicCast(OSData, result);
        if (data && data->getLength() >= 4 && data->getBytesNoCopy()) {
            value = read_le32((const uint8_t *)data->getBytesNoCopy());
            haveValue = true;
        }
    }
    OSSafeReleaseNULL(result);

    if (!haveValue || asus_wmi_value_unsupported(value)) {
        return kIOReturnUnsupported;
    }
    if (out_result) {
        *out_result = value;
    }
    return kIOReturnSuccess;
}

IOReturn AsusWMI::callWMNB(uint32_t method_id, uint32_t dev_id,
                           uint32_t param, uint32_t *out_result)
{
    if (!_lock) {
        return kIOReturnNotReady;
    }
    IOLockLock(_lock);
    IOReturn ret = callWMNBLocked(method_id, dev_id, param, out_result);
    IOLockUnlock(_lock);
    return ret;
}

IOReturn AsusWMI::detectDstsMethod()
{
    static const uint32_t candidates[] = {
        ASUS_WMI_DEVID_RSOC,
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY,
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO,
        ASUS_WMI_DEVID_THERMAL_CTRL,
    };
    static const uint32_t methods[] = {
        ASUS_WMI_METHODID_DSTS,
        ASUS_WMI_METHODID_DCTS,
    };

    for (unsigned int m = 0; m < sizeof(methods) / sizeof(methods[0]); m++) {
        for (unsigned int d = 0; d < sizeof(candidates) / sizeof(candidates[0]); d++) {
            uint32_t value = 0;
            if (callWMNB(methods[m], candidates[d], 0, &value) == kIOReturnSuccess) {
                _dstsMethodId = methods[m];
                return kIOReturnSuccess;
            }
        }
    }
    _dstsMethodId = ASUS_WMI_METHODID_DSTS;
    return kIOReturnUnsupported;
}

void AsusWMI::detectProfileDevId()
{
    static const uint32_t candidates[] = {
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY,
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO,
    };
    _profileDevId = 0;
    _profileSupported = false;
    for (unsigned int i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
        uint32_t value = 0;
        if (callWMNB(_dstsMethodId, candidates[i], 0, &value) == kIOReturnSuccess &&
            (value & kDstsPresence)) {
            _profileDevId = candidates[i];
            _profileSupported = true;
            return;
        }
    }
}

void AsusWMI::logDstsDiagnostics()
{
    static const uint32_t ids[] = {
        ASUS_WMI_DEVID_RSOC,
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY,
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO,
        ASUS_WMI_DEVID_THERMAL_CTRL,
        ASUS_WMI_DEVID_CPU_FAN_CTRL,
        ASUS_WMI_DEVID_GPU_FAN_CTRL,
        ASUS_WMI_DEVID_MID_FAN_CTRL,
        ASUS_WMI_DEVID_CPU_TEMP,
        ASUS_WMI_DEVID_GPU_TEMP,
        ASUS_WMI_DEVID_KBD_BACKLIGHT,
        ASUS_WMI_DEVID_DGPU,
        ASUS_WMI_DEVID_GPU_MUX,
        ASUS_WMI_DEVID_GPU_MUX_VIVO,
        ASUS_WMI_DEVID_EGPU_CONNECTED,
    };
    for (unsigned int i = 0; i < sizeof(ids) / sizeof(ids[0]); i++) {
        uint32_t raw = 0;
        IOReturn ret = callWMNB(_dstsMethodId, ids[i], 0, &raw);
        IOLog("AsusWMI: DSTS 0x%x ret=0x%x raw=0x%x\n", ids[i], ret, raw);
    }
}

void AsusWMI::timerFired(OSObject *owner, IOTimerEventSource *sender)
{
    AsusWMI *self = OSDynamicCast(AsusWMI, owner);
    if (self) {
        self->deferredStartTimerFired(sender);
    }
}

void AsusWMI::stopDeferredStartTimer()
{
    IOTimerEventSource *timer = nullptr;
    if (_lock) {
        IOLockLock(_lock);
    }
    timer = _deferredTimer;
    _deferredTimer = nullptr;
    if (_lock) {
        IOLockUnlock(_lock);
    }
    if (!timer) {
        return;
    }
    timer->cancelTimeout();
    IOWorkLoop *wl = getWorkLoop();
    if (wl) {
        wl->removeEventSource(timer);
    }
    timer->release();
}

bool AsusWMI::completeStart()
{
    bool stopping = true;
    if (_lock) {
        IOLockLock(_lock);
        stopping = _stopping;
        IOLockUnlock(_lock);
    }
    if (stopping) {
        return false;
    }

    if (!_provider && !_acpiNode) {
        if (!probeUACPI()) {
            return false;
        }
    }

    if (_lock) {
        IOLockLock(_lock);
        stopping = _stopping;
        IOLockUnlock(_lock);
    }
    if (stopping) {
        return false;
    }

    uint32_t result = 0;
    IOReturn initRet = callWMNB(ASUS_WMI_METHODID_INIT, 0, 0, &result);
    IOLog("AsusWMI: INIT ret=0x%x result=0x%x\n", initRet, result);

    IOReturn dstsRet = detectDstsMethod();
    IOLog("AsusWMI: DSTS method=0x%x ret=0x%x\n", _dstsMethodId, dstsRet);

    detectProfileDevId();
    IOLog("AsusWMI: profile support=%u dev_id=0x%x\n",
          _profileSupported ? 1u : 0u, _profileDevId);
    logDstsDiagnostics();

    if (_lock) {
        IOLockLock(_lock);
        stopping = _stopping;
        IOLockUnlock(_lock);
    }
    if (stopping) {
        return false;
    }

    registerService();
    return true;
}

void AsusWMI::deferredStartTimerFired(IOTimerEventSource *sender)
{
    bool stopping = true;
    if (_lock) {
        IOLockLock(_lock);
        stopping = _stopping;
        IOLockUnlock(_lock);
    }
    if (stopping) {
        if (sender) {
            sender->cancelTimeout();
        }
        return;
    }

    if (completeStart()) {
        return;
    }

    if (_lock) {
        IOLockLock(_lock);
        stopping = _stopping;
        IOLockUnlock(_lock);
    }
    if (stopping) {
        return;
    }
    if (_deferredRetries >= 50) {
        IOLog("AsusWMI: deferred start timed out waiting for ACPI\n");
        return;
    }
    _deferredRetries++;

    if (sender) {
        sender->setTimeoutMS(100);
    }
}

bool AsusWMI::start(IOService *provider)
{
    if (!IOService::start(provider)) {
        return false;
    }

    if (!_lock) {
        IOService::stop(provider);
        return false;
    }

    _provider = OSDynamicCast(IOACPIPlatformDevice, provider);
    if (_provider) {
        _provider->retain();
    } else if (provider &&
               (provider->metaCast("IOACPIPlatformExpert") ||
                provider->metaCast("PDACPIPlatformExpert"))) {
        _expert = provider;
        _expert->retain();
    } else {
        IOService::stop(provider);
        return false;
    }

    IOLockLock(_lock);
    _stopping = false;
    _userClient = nullptr;
    _acpiNode = nullptr;
    _profileSupported = false;
    _profileDevId = 0;
    _deferredRetries = 0;
    IOLockUnlock(_lock);

    if (!_provider) {
        /*
         * PureDarwin's PDACPIPlatformExpert registers itself before it loads
         * ACPI tables and initializes the uACPI namespace.  Retry the uACPI
         * lookup from a timer on the service work loop; stop() cancels the
         * timer and waits for it through removeEventSource().
         */
        IOWorkLoop *wl = getWorkLoop();
        if (!wl) {
            IOLog("AsusWMI: no work loop for deferred start\n");
            if (_provider) { _provider->release(); _provider = nullptr; }
            if (_expert) { _expert->release(); _expert = nullptr; }
            IOService::stop(provider);
            return false;
        }
        IOTimerEventSource *timer =
            IOTimerEventSource::timerEventSource(this, &AsusWMI::timerFired);
        if (!timer || wl->addEventSource(timer) != kIOReturnSuccess) {
            if (timer) {
                timer->release();
            }
            if (_expert) { _expert->release(); _expert = nullptr; }
            IOService::stop(provider);
            return false;
        }
        IOLockLock(_lock);
        _deferredTimer = timer;
        IOLockUnlock(_lock);
        timer->setTimeoutMS(100);
        return true;
    }

    if (!completeStart()) {
        if (_provider) { _provider->release(); _provider = nullptr; }
        if (_expert) { _expert->release(); _expert = nullptr; }
        IOService::stop(provider);
        return false;
    }
    return true;
}

void AsusWMI::stop(IOService *provider)
{
    /* Mark stopping first so an in-flight timer callback cannot register. */
    if (_lock) {
        IOLockLock(_lock);
        _stopping = true;
        IOLockUnlock(_lock);
    }
    /* Cancel the timer; removeEventSource() waits for a running callback. */
    stopDeferredStartTimer();

    IOACPIPlatformDevice *oldProvider = nullptr;
    IOService *oldExpert = nullptr;
    if (_lock) {
        IOLockLock(_lock);
    }
    _userClient = nullptr;
    oldProvider = _provider;
    _provider = nullptr;
    oldExpert = _expert;
    _expert = nullptr;
    _acpiNode = nullptr;
    if (_lock) {
        IOLockUnlock(_lock);
    }
    if (oldProvider) {
        oldProvider->release();
    }
    if (oldExpert) {
        oldExpert->release();
    }
    IOService::stop(provider);
}

bool AsusWMI::setUserClient(AsusWMIUserClient *uc)
{
    bool ok = false;
    if (!_lock) {
        return false;
    }
    IOLockLock(_lock);
    if (!_stopping && (!_userClient || _userClient == uc)) {
        _userClient = uc;
        ok = true;
    }
    IOLockUnlock(_lock);
    return ok;
}

void AsusWMI::clearUserClient(AsusWMIUserClient *uc)
{
    if (_lock) {
        IOLockLock(_lock);
    }
    if (_userClient == uc) {
        _userClient = nullptr;
    }
    if (_lock) {
        IOLockUnlock(_lock);
    }
}

IOReturn AsusWMI::newUserClient(task_t owningTask, void *securityID,
                                UInt32 type, OSDictionary *properties,
                                IOUserClient **handler)
{
    if (!handler) {
        return kIOReturnBadArgument;
    }
    if (type != 0) {
        return kIOReturnBadArgument;
    }
    IOReturn privRet = IOUserClient::clientHasPrivilege(
        securityID, kIOClientPrivilegeAdministrator);
    if (privRet != kIOReturnSuccess) {
        return kIOReturnNotPrivileged;
    }

    if (_lock) {
        IOLockLock(_lock);
        bool busy = _stopping || _userClient != nullptr;
        IOLockUnlock(_lock);
        if (busy) {
            return kIOReturnExclusiveAccess;
        }
    }

    AsusWMIUserClient *client = new AsusWMIUserClient;
    if (!client) {
        return kIOReturnNoMemory;
    }
    if (!client->initWithTask(owningTask, securityID, type, properties)) {
        client->release();
        return kIOReturnError;
    }
    if (!client->attach(this)) {
        client->release();
        return kIOReturnError;
    }
    if (!client->start(this)) {
        client->detach(this);
        client->release();
        return kIOReturnError;
    }
    *handler = client;
    return kIOReturnSuccess;
}

IOReturn AsusWMI::message(UInt32 type, IOService *provider, void *argument)
{
    if (type == kIOACPIMessageDeviceNotification &&
        (uintptr_t)argument == 0xFF) {
        void *node = nullptr;
        IOACPIPlatformDevice *prov = nullptr;
        AsusWMIUserClient *uc = nullptr;

        /* Snapshot state under the lock; never call ACPI or userspace under it. */
        if (_lock) {
            IOLockLock(_lock);
            if (!_stopping && _userClient) {
                node = _acpiNode;
                if (node) {
                    uc = _userClient;
                    uc->retain();
                } else if (_provider) {
                    prov = _provider;
                    prov->retain();
                    uc = _userClient;
                    uc->retain();
                }
            }
            IOLockUnlock(_lock);
        }

        if (uc) {
            UInt32 eventCode = 0;
            bool ok = false;
            if (node) {
                uacpi_object_array args = { nullptr, 0 };
                uacpi_u64 raw = 0;
                if (uacpi_eval_integer((uacpi_namespace_node *)node,
                                       "IANE", &args, &raw) == 0) {
                    eventCode = (UInt32)raw;
                    ok = true;
                }
            } else if (prov) {
                IOReturn ret = prov->evaluateInteger("IANE", &eventCode);
                ok = (ret == kIOReturnSuccess);
            }
            if (ok) {
                IOLog("AsusWMI: hotkey event=0x%x\n", (unsigned int)eventCode);
                uc->pushHotkeyEvent((uint32_t)eventCode);
            }
            uc->release();
        }
        if (prov) {
            prov->release();
        }
    }
    return IOService::message(type, provider, argument);
}

IOReturn AsusWMI::getStatus(uint32_t dev_id, uint32_t *out_status)
{
    if (!out_status) {
        return kIOReturnBadArgument;
    }
    if (!asus_wmi_dev_allowed(dev_id)) {
        return kIOReturnBadArgument;
    }
    uint32_t raw = 0;
    IOReturn ret = callWMNB(_dstsMethodId, dev_id, 0, &raw);
    if (ret != kIOReturnSuccess) {
        return ret;
    }
    if (!(raw & kDstsPresence)) {
        return kIOReturnUnsupported;
    }

    uint32_t value = raw & kDstsValueMask;
    if (dev_id == ASUS_WMI_DEVID_RSOC) {
        if (!asus_wmi_charge_limit_valid(value)) {
            return kIOReturnUnsupported;
        }
    } else if (dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY ||
               dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO) {
        if (!asus_wmi_profile_from_raw(dev_id, raw, &value)) {
            return kIOReturnUnsupported;
        }
    } else if (dev_id == ASUS_WMI_DEVID_GPU_MUX ||
               dev_id == ASUS_WMI_DEVID_GPU_MUX_VIVO ||
               dev_id == ASUS_WMI_DEVID_DGPU ||
               dev_id == ASUS_WMI_DEVID_GPU_MODE ||
               dev_id == ASUS_WMI_DEVID_EGPU_CONNECTED ||
               dev_id == ASUS_WMI_DEVID_EGPU) {
        if (raw & ASUS_WMI_DSTS_UNKNOWN_BIT) {
            return kIOReturnUnsupported;
        }
        value = raw & ASUS_WMI_DSTS_STATUS_BIT;
    }
    *out_status = value;
    return kIOReturnSuccess;
}

IOReturn AsusWMI::setChargeLimit(uint32_t limit)
{
    if (!asus_wmi_charge_limit_valid(limit)) {
        return kIOReturnBadArgument;
    }
    uint32_t result = 0;
    IOReturn ret = callWMNB(ASUS_WMI_METHODID_DEVS, ASUS_WMI_DEVID_RSOC,
                            limit, &result);
    if (ret != kIOReturnSuccess) {
        return ret;
    }
    if (result != 1u) {
        return kIOReturnError;
    }
    return kIOReturnSuccess;
}

IOReturn AsusWMI::profileGet(uint32_t *out_profile)
{
    if (!out_profile) {
        return kIOReturnBadArgument;
    }
    if (!_profileSupported || _profileDevId == 0) {
        return kIOReturnUnsupported;
    }
    return getStatus(_profileDevId, out_profile);
}

IOReturn AsusWMI::profileSet(uint32_t profile)
{
    if (!asus_wmi_profile_valid(profile)) {
        return kIOReturnBadArgument;
    }
    if (!_profileSupported || _profileDevId == 0) {
        return kIOReturnUnsupported;
    }
    uint32_t raw = asus_wmi_profile_to_raw(_profileDevId, profile);
    return callWMNB(ASUS_WMI_METHODID_DEVS, _profileDevId, raw, nullptr);
}

IOReturn AsusWMI::setKbdBacklight(uint32_t level)
{
    if (!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_KBD_BACKLIGHT, level)) {
        return kIOReturnBadArgument;
    }
    /* Linux asus-wmi sets bit 7 together with the level (0x80 | level). */
    return callWMNB(ASUS_WMI_METHODID_DEVS, ASUS_WMI_DEVID_KBD_BACKLIGHT,
                    0x80u | (level & 0x7Fu), nullptr);
}

IOReturn AsusWMI::setDev(uint32_t dev_id, uint32_t value)
{
    if (!asus_wmi_dev_allowed(dev_id) || !asus_wmi_dev_writable(dev_id)) {
        return kIOReturnBadArgument;
    }
    if (!asus_wmi_value_valid_for_dev(dev_id, value)) {
        return kIOReturnBadArgument;
    }
    uint32_t result = 0;
    IOReturn ret = callWMNB(ASUS_WMI_METHODID_DEVS, dev_id, value, &result);
    if (ret != kIOReturnSuccess) {
        return ret;
    }
    if (dev_id == ASUS_WMI_DEVID_GPU_MUX ||
        dev_id == ASUS_WMI_DEVID_GPU_MUX_VIVO) {
        if (result != 1u) {
            return kIOReturnError;
        }
    } else if (result > 1u) {
        return kIOReturnError;
    }
    return kIOReturnSuccess;
}

IOReturn AsusWMI::readSensorDev(uint32_t dev_id, uint32_t *out_value)
{
    uint32_t raw = 0;
    IOReturn ret = callWMNB(_dstsMethodId, dev_id, 0, &raw);
    if (ret != kIOReturnSuccess) {
        return ret;
    }
    if (!(raw & kDstsPresence)) {
        return kIOReturnUnsupported;
    }
    if (out_value) {
        *out_value = raw;
    }
    return kIOReturnSuccess;
}

IOReturn AsusWMI::convertSensor(uint32_t sensor_id, uint32_t raw, uint32_t *out_value)
{
    switch (sensor_id) {
    case ASUS_WMI_SENSOR_CPU_TEMP: {
        /* THERMAL_CTRL reports tenths of Kelvin in the low 16 bits. */
        uint32_t v = raw & kDstsValueMask;
        if (v < 2731u) {
            return kIOReturnUnsupported;
        }
        *out_value = (v - 2731u) * 100u;
        return kIOReturnSuccess;
    }
    case ASUS_WMI_SENSOR_CPU_FAN_RPM:
    case ASUS_WMI_SENSOR_GPU_FAN_RPM: {
        /* FAN_CTRL reports units of 100 RPM. */
        uint32_t v = raw & kDstsValueMask;
        if (v > 300u) {
            return kIOReturnUnsupported;
        }
        *out_value = v * 100u;
        return kIOReturnSuccess;
    }
    case ASUS_WMI_SENSOR_GPU_MUX:
        *out_value = raw & 0x1u;
        return kIOReturnSuccess;
    case ASUS_WMI_SENSOR_DGPU:
    case ASUS_WMI_SENSOR_EGPU_CONNECTED:
        *out_value = raw & 0x1u;
        return kIOReturnSuccess;
    case ASUS_WMI_SENSOR_BACKLIGHT:
        *out_value = raw & ASUS_WMI_DSTS_BRIGHTNESS_MASK;
        return kIOReturnSuccess;
    case ASUS_WMI_SENSOR_BRIGHTNESS:
        *out_value = raw & ASUS_WMI_DSTS_BRIGHTNESS_MASK;
        return kIOReturnSuccess;
    case ASUS_WMI_SENSOR_KBD_BACKLIGHT: {
        uint32_t v = raw & kDstsValueMask;
        if (v == 0x8000u) {
            v = 0;
        }
        v &= 0x7u;
        if (v > 3u) {
            return kIOReturnUnsupported;
        }
        *out_value = v;
        return kIOReturnSuccess;
    }
    default:
        return kIOReturnUnsupported;
    }
}

IOReturn AsusWMI::sensorsRead(uint32_t sensor_id, uint32_t *out_value)
{
    if (!out_value) {
        return kIOReturnBadArgument;
    }
    uint32_t raw = 0;
    IOReturn ret = kIOReturnUnsupported;

    switch (sensor_id) {
    case ASUS_WMI_SENSOR_CPU_TEMP: {
        /* Newer ROG models report Celsius in 0x00120094. */
        ret = readSensorDev(ASUS_WMI_DEVID_CPU_TEMP, &raw);
        if (ret == kIOReturnSuccess) {
            uint32_t v = raw & kDstsValueMask;
            if (v <= 150u) {
                *out_value = v * 1000u;
                return kIOReturnSuccess;
            }
        }
        /* Older models use THERMAL_CTRL in tenths of Kelvin. */
        ret = readSensorDev(ASUS_WMI_DEVID_THERMAL_CTRL, &raw);
        break;
    }
    case ASUS_WMI_SENSOR_GPU_TEMP:
        /* ROG models report GPU Celsius in 0x00120097. */
        ret = readSensorDev(ASUS_WMI_DEVID_GPU_TEMP, &raw);
        if (ret == kIOReturnSuccess) {
            uint32_t v = raw & kDstsValueMask;
            if (v > 150u) {
                return kIOReturnUnsupported;
            }
            *out_value = v * 1000u;
            return kIOReturnSuccess;
        }
        return ret;
    case ASUS_WMI_SENSOR_CPU_FAN_RPM:
        ret = readSensorDev(ASUS_WMI_DEVID_CPU_FAN_CTRL, &raw);
        break;
    case ASUS_WMI_SENSOR_GPU_FAN_RPM:
        ret = readSensorDev(ASUS_WMI_DEVID_GPU_FAN_CTRL, &raw);
        break;
    case ASUS_WMI_SENSOR_GPU_MUX:
        ret = readSensorDev(ASUS_WMI_DEVID_GPU_MUX, &raw);
        if (ret != kIOReturnSuccess) {
            ret = readSensorDev(ASUS_WMI_DEVID_GPU_MUX_VIVO, &raw);
        }
        break;
    case ASUS_WMI_SENSOR_DGPU:
        ret = readSensorDev(ASUS_WMI_DEVID_DGPU, &raw);
        if (ret != kIOReturnSuccess) {
            ret = readSensorDev(ASUS_WMI_DEVID_GPU_MODE, &raw);
        }
        break;
    case ASUS_WMI_SENSOR_BACKLIGHT:
        ret = readSensorDev(ASUS_WMI_DEVID_BACKLIGHT, &raw);
        break;
    case ASUS_WMI_SENSOR_BRIGHTNESS:
        ret = readSensorDev(ASUS_WMI_DEVID_BRIGHTNESS, &raw);
        break;
    case ASUS_WMI_SENSOR_KBD_BACKLIGHT:
        ret = readSensorDev(ASUS_WMI_DEVID_KBD_BACKLIGHT, &raw);
        break;
    case ASUS_WMI_SENSOR_EGPU_CONNECTED:
        ret = readSensorDev(ASUS_WMI_DEVID_EGPU_CONNECTED, &raw);
        break;
    default:
        return kIOReturnUnsupported;
    }

    if (ret != kIOReturnSuccess) {
        return ret;
    }
    return convertSensor(sensor_id, raw, out_value);
}
