#include "PDBacklight.h"
#include "PDBacklightUserClient.h"
#include "compat/uacpi.h"

#include <IOKit/IOLib.h>
#include <IOKit/IOTimerEventSource.h>
#include <IOKit/IOWorkLoop.h>
#include <libkern/c++/OSArray.h>
#include <libkern/c++/OSNumber.h>

namespace {

struct BacklightUacpiMatch {
    uacpi_namespace_node *node;
    pdbacklight::LevelTable levels;
    bool have;
};

bool parseLevelsOSObject(OSObject *object, pdbacklight::LevelTable *out)
{
    OSArray *array = OSDynamicCast(OSArray, object);
    if (!array || !out) {
        return false;
    }
    uint32_t count = array->getCount();
    if (count < 2) {
        return false;
    }

    uint32_t values[pdbacklight::kMaxLevels];
    uint32_t used = 0;
    for (uint32_t i = 0; i < count && used < pdbacklight::kMaxLevels; i++) {
        OSNumber *number = OSDynamicCast(OSNumber, array->getObject(i));
        if (!number) {
            return false;
        }
        uint64_t value = number->unsigned64BitValue();
        if (value > 0xFFFFFFFFu) {
            return false;
        }
        values[used++] = (uint32_t)value;
    }
    return pdbacklight::buildLevelTable(values, used, out);
}

bool uacpiNodeHasMethods(uacpi_namespace_node *node)
{
    static const char *const methods[] = { "_BCL", "_BCM", "_BQC" };
    for (unsigned int i = 0; i < sizeof(methods) / sizeof(methods[0]); i++) {
        uacpi_namespace_node *method = nullptr;
        if (uacpi_namespace_node_find(node, methods[i], &method) !=
            UACPI_STATUS_OK || !method) {
            return false;
        }
    }
    return true;
}

bool uacpiNodeNameEquals(const uacpi_object_name &name, const char *wanted)
{
    size_t length = 0;
    while (wanted[length] != 0 && length < 4) {
        length++;
    }
    for (size_t i = 0; i < 4; i++) {
        char expected = (i < length) ? wanted[i] : '_';
        if (name.text[i] != expected) {
            return false;
        }
    }
    return true;
}

bool uacpiNodeIsPreferred(uacpi_namespace_node *node)
{
    uacpi_object_name name = uacpi_namespace_node_name(node);
    return uacpiNodeNameEquals(name, "LCD") ||
           uacpiNodeNameEquals(name, "LCD0") ||
           uacpiNodeNameEquals(name, "PNLF");
}

bool parseLevelsUACPI(uacpi_namespace_node *node,
                      pdbacklight::LevelTable *out)
{
    uacpi_object_array noArgs = { nullptr, 0 };
    uacpi_object *object = nullptr;
    if (uacpi_eval_package(node, "_BCL", &noArgs, &object) !=
        UACPI_STATUS_OK || !object) {
        return false;
    }

    uacpi_object_array package = { nullptr, 0 };
    bool ok = false;
    if (uacpi_object_get_package(object, &package) == UACPI_STATUS_OK &&
        package.objects && package.count >= 2) {
        uint32_t values[pdbacklight::kMaxLevels];
        uint32_t used = 0;
        ok = true;
        for (uacpi_size i = 0;
             i < package.count && used < pdbacklight::kMaxLevels; i++) {
            uacpi_u64 value = 0;
            if (!package.objects[i] ||
                uacpi_object_get_integer(package.objects[i], &value) !=
                    UACPI_STATUS_OK ||
                value > 0xFFFFFFFFu) {
                ok = false;
                break;
            }
            values[used++] = (uint32_t)value;
        }
        if (ok) {
            ok = pdbacklight::buildLevelTable(values, used, out);
        }
    }

    uacpi_object_unref(object);
    return ok;
}

bool readCurrentUACPI(uacpi_namespace_node *node, uint32_t *out)
{
    if (!node || !out) {
        return false;
    }
    uacpi_object_array noArgs = { nullptr, 0 };
    uacpi_u64 raw = 0;
    if (uacpi_eval_integer(node, "_BQC", &noArgs, &raw) != UACPI_STATUS_OK ||
        raw > 0xFFFFFFFFu) {
        return false;
    }
    *out = (uint32_t)raw;
    return true;
}

IOReturn writeRawUACPI(uacpi_namespace_node *node, uint32_t level)
{
    if (!node) {
        return kIOReturnNotReady;
    }
    uacpi_object *arg = uacpi_object_create_integer((uacpi_u64)level);
    if (!arg) {
        return kIOReturnNoMemory;
    }
    uacpi_object *objects[1] = { arg };
    uacpi_object_array args = { objects, 1 };
    uacpi_status status = uacpi_execute(node, "_BCM", &args);
    uacpi_object_unref(arg);
    return status == UACPI_STATUS_OK ? kIOReturnSuccess : kIOReturnError;
}

uacpi_iteration_decision backlightUacpiCallback(
    void *user, uacpi_namespace_node *node, uacpi_u32)
{
    BacklightUacpiMatch *match = (BacklightUacpiMatch *)user;
    if (!match || !node) {
        return UACPI_ITERATION_DECISION_CONTINUE;
    }
    if (!uacpiNodeHasMethods(node)) {
        return UACPI_ITERATION_DECISION_CONTINUE;
    }

    pdbacklight::LevelTable table;
    if (!parseLevelsUACPI(node, &table)) {
        return UACPI_ITERATION_DECISION_CONTINUE;
    }
    uint32_t raw = 0;
    if (!readCurrentUACPI(node, &raw)) {
        return UACPI_ITERATION_DECISION_CONTINUE;
    }

    if (uacpiNodeIsPreferred(node)) {
        match->node = node;
        match->levels = table;
        match->have = true;
        return UACPI_ITERATION_DECISION_BREAK;
    }
    if (!match->have) {
        match->node = node;
        match->levels = table;
        match->have = true;
    }
    return UACPI_ITERATION_DECISION_CONTINUE;
}

} /* namespace */

OSDefineMetaClassAndStructors(PDBacklight, IOService)

bool PDBacklight::init(OSDictionary *dictionary)
{
    _provider = nullptr;
    _expert = nullptr;
    _acpiNode = nullptr;
    _lock = nullptr;
    _deferredTimer = nullptr;
    _deferredRetries = 0;
    _stopping = false;
    pdbacklight::clearTable(&_levels);
    if (!IOService::init(dictionary)) {
        return false;
    }
    _lock = IOLockAlloc();
    return _lock != nullptr;
}

void PDBacklight::free()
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
    IOService::free();
}

bool PDBacklight::loadLevelsACPIDevice(IOACPIPlatformDevice *dev,
                                       pdbacklight::LevelTable *out)
{
    if (!dev || !out) {
        return false;
    }
    OSObject *object = nullptr;
    IOReturn ret = dev->evaluateObject("_BCL", &object);
    if (ret != kIOReturnSuccess || !object) {
        OSSafeReleaseNULL(object);
        return false;
    }
    bool ok = parseLevelsOSObject(object, out);
    OSSafeReleaseNULL(object);
    return ok;
}

bool PDBacklight::readCurrentACPIDevice(IOACPIPlatformDevice *dev,
                                        uint32_t *out)
{
    if (!dev || !out) {
        return false;
    }
    OSObject *object = nullptr;
    IOReturn ret = dev->evaluateObject("_BQC", &object);
    if (ret != kIOReturnSuccess || !object) {
        OSSafeReleaseNULL(object);
        return false;
    }
    OSNumber *number = OSDynamicCast(OSNumber, object);
    bool ok = false;
    if (number) {
        uint64_t value = number->unsigned64BitValue();
        if (value <= 0xFFFFFFFFu) {
            *out = (uint32_t)value;
            ok = true;
        }
    }
    OSSafeReleaseNULL(object);
    return ok;
}

IOReturn PDBacklight::writeRawACPIDevice(IOACPIPlatformDevice *dev,
                                         uint32_t level)
{
    if (!dev) {
        return kIOReturnNotReady;
    }
    OSNumber *arg = OSNumber::withNumber((uint64_t)level, 32);
    if (!arg) {
        return kIOReturnNoMemory;
    }
    OSObject *params[1] = { arg };
    OSObject *result = nullptr;
    IOReturn ret = dev->evaluateObject("_BCM", &result, params, 1);
    OSSafeReleaseNULL(result);
    arg->release();
    return ret;
}

bool PDBacklight::probeACPIDevice(IOService *provider)
{
    IOACPIPlatformDevice *dev = OSDynamicCast(IOACPIPlatformDevice, provider);
    if (!dev) {
        return false;
    }
    if (dev->validateObject("_BCL") != kIOReturnSuccess ||
        dev->validateObject("_BCM") != kIOReturnSuccess ||
        dev->validateObject("_BQC") != kIOReturnSuccess) {
        return false;
    }

    pdbacklight::LevelTable table;
    if (!loadLevelsACPIDevice(dev, &table)) {
        return false;
    }
    uint32_t raw = 0;
    if (!readCurrentACPIDevice(dev, &raw)) {
        return false;
    }
    return true;
}

PDBacklight::UacpiLookupResult PDBacklight::lookupUACPI(
    pdbacklight::LevelTable *out, void **outNode)
{
    if (!out || !outNode) {
        return kUacpiNotFound;
    }
    if (uacpi_get_current_init_level() < UACPI_INIT_LEVEL_NAMESPACE_LOADED) {
        return kUacpiNotReady;
    }
    uacpi_namespace_node *root = uacpi_namespace_root();
    if (!root) {
        return kUacpiNotReady;
    }

    BacklightUacpiMatch match;
    match.node = nullptr;
    match.have = false;
    pdbacklight::clearTable(&match.levels);

    uacpi_status status = uacpi_namespace_for_each_child(
        root, backlightUacpiCallback, nullptr, UACPI_OBJECT_DEVICE_BIT,
        UACPI_MAX_DEPTH_ANY, &match);
    if (status != UACPI_STATUS_OK) {
        IOLog("PDBacklight: uACPI namespace scan failed status=%d\n", status);
        return kUacpiNotFound;
    }
    if (!match.have || !match.node) {
        return kUacpiNotFound;
    }

    *out = match.levels;
    *outNode = match.node;
    return kUacpiFound;
}

IOService *PDBacklight::probe(IOService *provider, SInt32 *score)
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
         * PureDarwin's PDACPIPlatformExpert keeps the ACPI namespace inside
         * uACPI.  The namespace may not be loaded yet, so start() checks it
         * and either registers immediately, refuses, or defers via a timer.
         */
        match = true;
    }
    if (!match) {
        return nullptr;
    }
    return IOService::probe(provider, score);
}

void PDBacklight::logReady(const char *backend)
{
    IOLog("PDBacklight: %s backlight ready min=%u max=%u levels=%u\n",
          backend ? backend : "ACPI", _levels.min, _levels.max, _levels.count);
}

bool PDBacklight::start(IOService *provider)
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
        pdbacklight::LevelTable table;
        if (!probeACPIDevice(provider) ||
            !loadLevelsACPIDevice(_provider, &table)) {
            _provider = nullptr;
            IOService::stop(provider);
            return false;
        }
        _provider->retain();
        IOLockLock(_lock);
        _stopping = false;
        _expert = nullptr;
        _acpiNode = nullptr;
        _deferredRetries = 0;
        _levels = table;
        IOLockUnlock(_lock);
        logReady("ACPI");
        registerService();
        return true;
    }

    if (provider->metaCast("IOACPIPlatformExpert") ||
        provider->metaCast("PDACPIPlatformExpert")) {
        _expert = provider;
        _expert->retain();
        IOLockLock(_lock);
        _stopping = false;
        _provider = nullptr;
        _acpiNode = nullptr;
        _deferredRetries = 0;
        pdbacklight::clearTable(&_levels);
        IOLockUnlock(_lock);

        pdbacklight::LevelTable table;
        void *node = nullptr;
        UacpiLookupResult result = lookupUACPI(&table, &node);
        if (result == kUacpiFound) {
            IOLockLock(_lock);
            if (!_stopping) {
                _acpiNode = node;
                _levels = table;
            }
            IOLockUnlock(_lock);
            logReady("uACPI");
            registerService();
            return true;
        }
        if (result == kUacpiNotFound) {
            IOLog("PDBacklight: no ACPI device with _BCL/_BCM/_BQC; refusing to load\n");
            if (_expert) {
                _expert->release();
                _expert = nullptr;
            }
            IOService::stop(provider);
            return false;
        }

        IOWorkLoop *workLoop = getWorkLoop();
        if (!workLoop) {
            IOLog("PDBacklight: no work loop for deferred start\n");
            if (_expert) {
                _expert->release();
                _expert = nullptr;
            }
            IOService::stop(provider);
            return false;
        }
        IOTimerEventSource *timer =
            IOTimerEventSource::timerEventSource(this, &PDBacklight::timerFired);
        if (!timer || workLoop->addEventSource(timer) != kIOReturnSuccess) {
            if (timer) {
                timer->release();
            }
            if (_expert) {
                _expert->release();
                _expert = nullptr;
            }
            IOService::stop(provider);
            return false;
        }
        IOLockLock(_lock);
        _deferredTimer = timer;
        IOLockUnlock(_lock);
        timer->setTimeoutMS(100);
        return true;
    }

    IOService::stop(provider);
    return false;
}

void PDBacklight::stopDeferredStartTimer()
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
    IOWorkLoop *workLoop = getWorkLoop();
    if (workLoop) {
        workLoop->removeEventSource(timer);
    }
    timer->release();
}

void PDBacklight::timerFired(OSObject *owner, IOTimerEventSource *sender)
{
    PDBacklight *self = OSDynamicCast(PDBacklight, owner);
    if (self) {
        self->deferredStartTimerFired(sender);
    }
}

void PDBacklight::deferredStartTimerFired(IOTimerEventSource *sender)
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

    pdbacklight::LevelTable table;
    void *node = nullptr;
    UacpiLookupResult result = lookupUACPI(&table, &node);
    if (result == kUacpiFound) {
        bool ready = false;
        if (_lock) {
            IOLockLock(_lock);
            if (!_stopping) {
                _acpiNode = node;
                _levels = table;
                ready = true;
            }
            IOLockUnlock(_lock);
        }
        if (ready) {
            logReady("uACPI");
            registerService();
        }
        return;
    }
    if (result == kUacpiNotFound) {
        IOLog("PDBacklight: no ACPI device with _BCL/_BCM/_BQC; refusing to load\n");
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
        IOLog("PDBacklight: deferred start timed out waiting for ACPI\n");
        return;
    }
    _deferredRetries++;
    if (sender) {
        sender->setTimeoutMS(100);
    }
}

void PDBacklight::stop(IOService *provider)
{
    if (_lock) {
        IOLockLock(_lock);
        _stopping = true;
        IOLockUnlock(_lock);
    }
    stopDeferredStartTimer();

    IOACPIPlatformDevice *oldProvider = nullptr;
    IOService *oldExpert = nullptr;
    if (_lock) {
        IOLockLock(_lock);
    }
    oldProvider = _provider;
    _provider = nullptr;
    oldExpert = _expert;
    _expert = nullptr;
    _acpiNode = nullptr;
    pdbacklight::clearTable(&_levels);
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

IOReturn PDBacklight::newUserClient(task_t owningTask, void *securityID,
                                    UInt32 type, OSDictionary *properties,
                                    IOUserClient **handler)
{
    if (!handler) {
        return kIOReturnBadArgument;
    }
    if (type != 0) {
        return kIOReturnBadArgument;
    }
    if (_lock) {
        IOLockLock(_lock);
        bool unavailable = _stopping || (!_provider && !_acpiNode);
        IOLockUnlock(_lock);
        if (unavailable) {
            return kIOReturnNotReady;
        }
    } else {
        return kIOReturnNotReady;
    }

    PDBacklightUserClient *client = new PDBacklightUserClient;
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

bool PDBacklight::readCurrentLocked(uint32_t *out)
{
    if (_provider) {
        return readCurrentACPIDevice(_provider, out);
    }
    if (_acpiNode) {
        return readCurrentUACPI((uacpi_namespace_node *)_acpiNode, out);
    }
    return false;
}

IOReturn PDBacklight::writeRawLocked(uint32_t level)
{
    if (_levels.count == 0 || _levels.max < _levels.min) {
        return kIOReturnNotReady;
    }
    if (level < _levels.min || level > _levels.max) {
        return kIOReturnBadArgument;
    }
    if (_provider) {
        return writeRawACPIDevice(_provider, level);
    }
    if (_acpiNode) {
        return writeRawUACPI((uacpi_namespace_node *)_acpiNode, level);
    }
    return kIOReturnNotReady;
}

IOReturn PDBacklight::getInfo(uint32_t *outPercent, uint32_t *outRaw,
                              uint32_t *outMin, uint32_t *outMax)
{
    if (!outPercent || !outRaw || !outMin || !outMax) {
        return kIOReturnBadArgument;
    }
    *outPercent = 0;
    *outRaw = 0;
    *outMin = 0;
    *outMax = 0;
    if (!_lock) {
        return kIOReturnNotReady;
    }

    IOLockLock(_lock);
    if (_stopping || (!_provider && !_acpiNode) || _levels.count == 0) {
        IOLockUnlock(_lock);
        return kIOReturnNotReady;
    }
    uint32_t raw = 0;
    IOReturn ret = readCurrentLocked(&raw);
    if (ret == kIOReturnSuccess) {
        *outPercent = pdbacklight::percentFromRaw(_levels, raw);
        *outRaw = raw;
        *outMin = _levels.min;
        *outMax = _levels.max;
    }
    IOLockUnlock(_lock);
    return ret;
}

IOReturn PDBacklight::setPercent(uint32_t percent, uint32_t *outActualPercent)
{
    if (outActualPercent) {
        *outActualPercent = 0;
    }
    if (percent > 100) {
        return kIOReturnBadArgument;
    }
    if (!_lock) {
        return kIOReturnNotReady;
    }

    IOLockLock(_lock);
    if (_stopping || (!_provider && !_acpiNode) || _levels.count == 0) {
        IOLockUnlock(_lock);
        return kIOReturnNotReady;
    }
    uint32_t level = pdbacklight::rawFromPercent(_levels, percent);
    IOReturn ret = writeRawLocked(level);
    if (ret == kIOReturnSuccess) {
        uint32_t current = level;
        if (readCurrentLocked(&current) != kIOReturnSuccess) {
            current = level;
        }
        if (outActualPercent) {
            *outActualPercent = pdbacklight::percentFromRaw(_levels, current);
        }
    }
    IOLockUnlock(_lock);
    return ret;
}
