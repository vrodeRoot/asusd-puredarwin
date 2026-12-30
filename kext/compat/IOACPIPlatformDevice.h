#ifndef ASUSWMI_COMPAT_IOACPIPLATFORMDEVICE_H
#define ASUSWMI_COMPAT_IOACPIPLATFORMDEVICE_H

/*
 * Fallback declarations for building outside an Apple Kernel.framework SDK.
 * The real header is preferred by AsusWMI.h whenever it is available.
 */
#include <IOKit/IOService.h>

class IOACPIPlatformDevice : public IOService {
    OSDeclareAbstractStructors(IOACPIPlatformDevice)
public:
    virtual IOReturn evaluateObject(const char *objectName,
                                    OSObject **result = 0,
                                    OSObject *params[] = 0,
                                    IOItemCount paramCount = 0,
                                    IOOptionBits options = 0);
    virtual IOReturn evaluateInteger(const char *objectName,
                                     UInt32 *resultInt32,
                                     OSObject *params[] = 0,
                                     IOItemCount paramCount = 0,
                                     IOOptionBits options = 0);
};

#endif /* ASUSWMI_COMPAT_IOACPIPLATFORMDEVICE_H */
