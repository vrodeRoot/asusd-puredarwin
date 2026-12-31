#ifndef ASUSWMI_IDS_H
#define ASUSWMI_IDS_H

#include <stdint.h>

/*
 * Constants shared by the AsusWMI kernel extension, its user client and the
 * host-side validation tests. Values are taken from the Linux asus-wmi
 * interface documented in docs/kext_contract.md.
 */

/* ACPI/WMI method identifiers (WMNB). */
#define ASUS_WMI_METHODID_INIT 0x54494E49u /* "INIT" */
#define ASUS_WMI_METHODID_DSTS 0x53545344u /* "DSTS" */
#define ASUS_WMI_METHODID_DCTS 0x53544344u /* "DCTS" (older firmware) */
#define ASUS_WMI_METHODID_DEVS 0x53564544u /* "DEVS" */

#define ASUS_WMI_UNSUPPORTED_METHOD 0xFFFFFFFEu

/* DSTS result bits. */
#define ASUS_WMI_DSTS_STATUS_BIT 0x00000001u
#define ASUS_WMI_DSTS_UNKNOWN_BIT 0x00000002u
#define ASUS_WMI_DSTS_PRESENCE_BIT 0x00010000u
#define ASUS_WMI_DSTS_USER_BIT 0x00020000u
#define ASUS_WMI_DSTS_BIOS_BIT 0x00040000u
#define ASUS_WMI_DSTS_BRIGHTNESS_MASK 0x000000FFu
#define ASUS_WMI_DSTS_MAX_BRIGTH_MASK 0x0000FF00u
#define ASUS_WMI_DSTS_LIGHTBAR_MASK 0x0000000Fu

/* Whitelisted ASUS WMI device IDs. */
#define ASUS_WMI_DEVID_THERMAL_CTRL 0x00110011u
#define ASUS_WMI_DEVID_CPU_FAN_CTRL 0x00110013u
#define ASUS_WMI_DEVID_GPU_FAN_CTRL 0x00110014u
#define ASUS_WMI_DEVID_MID_FAN_CTRL 0x00110031u
#define ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO 0x00110019u
#define ASUS_WMI_DEVID_CPU_TEMP 0x00120094u
#define ASUS_WMI_DEVID_GPU_TEMP 0x00120097u
#define ASUS_WMI_DEVID_RSOC 0x00120057u
#define ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY 0x00120075u
/* Legacy alias: this DevID is the GPU temperature sensor. */
#define ASUS_WMI_DEVID_DGPU_POWER_STATE ASUS_WMI_DEVID_GPU_TEMP
#define ASUS_WMI_DEVID_BACKLIGHT 0x00050011u
#define ASUS_WMI_DEVID_BRIGHTNESS 0x00050012u
#define ASUS_WMI_DEVID_KBD_BACKLIGHT 0x00050021u
#define ASUS_WMI_DEVID_GPU_MUX 0x00090016u
#define ASUS_WMI_DEVID_EGPU_CONNECTED 0x00090018u
#define ASUS_WMI_DEVID_EGPU 0x00090019u
#define ASUS_WMI_DEVID_DGPU 0x00090020u
#define ASUS_WMI_DEVID_GPU_MUX_VIVO 0x00090026u
#define ASUS_WMI_DEVID_GPU_MODE 0x00090120u

/* Charge limit policy enforced in both Rust and the kernel. */
#define ASUS_WMI_CHARGE_LIMIT_MIN 40u
#define ASUS_WMI_CHARGE_LIMIT_MAX 100u

/* Platform profile values. Must match rog_platform::platform::PlatformProfile. */
enum {
    ASUS_WMI_PROFILE_BALANCED = 0,
    ASUS_WMI_PROFILE_PERFORMANCE = 1,
    ASUS_WMI_PROFILE_QUIET = 2,
    ASUS_WMI_PROFILE_COUNT = 3
};

/* Sensor IDs used by selector 5 (SensorsRead). */
enum {
    ASUS_WMI_SENSOR_CPU_TEMP = 0,
    ASUS_WMI_SENSOR_GPU_TEMP = 1,
    ASUS_WMI_SENSOR_CPU_FAN_RPM = 2,
    ASUS_WMI_SENSOR_GPU_FAN_RPM = 3,
    ASUS_WMI_SENSOR_GPU_MUX = 4,
    ASUS_WMI_SENSOR_DGPU = 5,
    ASUS_WMI_SENSOR_BACKLIGHT = 6,
    ASUS_WMI_SENSOR_BRIGHTNESS = 7,
    ASUS_WMI_SENSOR_KBD_BACKLIGHT = 8,
    ASUS_WMI_SENSOR_EGPU_CONNECTED = 9,
    ASUS_WMI_SENSOR_COUNT = 10
};

static inline bool asus_wmi_dev_readable(uint32_t dev_id)
{
    switch (dev_id) {
    case ASUS_WMI_DEVID_RSOC:
    case ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY:
    case ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO:
    case ASUS_WMI_DEVID_THERMAL_CTRL:
    case ASUS_WMI_DEVID_CPU_FAN_CTRL:
    case ASUS_WMI_DEVID_GPU_FAN_CTRL:
    case ASUS_WMI_DEVID_MID_FAN_CTRL:
    case ASUS_WMI_DEVID_CPU_TEMP:
    case ASUS_WMI_DEVID_GPU_TEMP:
    case ASUS_WMI_DEVID_GPU_MUX:
    case ASUS_WMI_DEVID_GPU_MUX_VIVO:
    case ASUS_WMI_DEVID_DGPU:
    case ASUS_WMI_DEVID_GPU_MODE:
    case ASUS_WMI_DEVID_EGPU_CONNECTED:
    case ASUS_WMI_DEVID_EGPU:
    case ASUS_WMI_DEVID_BACKLIGHT:
    case ASUS_WMI_DEVID_BRIGHTNESS:
    case ASUS_WMI_DEVID_KBD_BACKLIGHT:
        return true;
    default:
        return false;
    }
}

static inline bool asus_wmi_dev_writable(uint32_t dev_id)
{
    switch (dev_id) {
    case ASUS_WMI_DEVID_RSOC:
    case ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY:
    case ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO:
    case ASUS_WMI_DEVID_KBD_BACKLIGHT:
    case ASUS_WMI_DEVID_GPU_MUX:
    case ASUS_WMI_DEVID_GPU_MUX_VIVO:
    case ASUS_WMI_DEVID_DGPU:
        return true;
    default:
        return false;
    }
}

/* Single whitelist gate used by every user-facing WMI path. */
static inline bool asus_wmi_dev_allowed(uint32_t dev_id)
{
    return asus_wmi_dev_readable(dev_id) || asus_wmi_dev_writable(dev_id);
}

static inline bool asus_wmi_charge_limit_valid(uint32_t value)
{
    return value >= ASUS_WMI_CHARGE_LIMIT_MIN &&
           value <= ASUS_WMI_CHARGE_LIMIT_MAX;
}

static inline bool asus_wmi_profile_valid(uint32_t value)
{
    return value < ASUS_WMI_PROFILE_COUNT;
}

static inline bool asus_wmi_value_valid_for_dev(uint32_t dev_id, uint32_t value)
{
    if (dev_id == ASUS_WMI_DEVID_RSOC) {
        return asus_wmi_charge_limit_valid(value);
    }
    if (dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY ||
        dev_id == ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO) {
        return asus_wmi_profile_valid(value);
    }
    if (dev_id == ASUS_WMI_DEVID_KBD_BACKLIGHT) {
        /* DEVS accepts a plain level or Linux's 0x80 | level form. */
        uint32_t level = value & 0x7Fu;
        if (level > 3u) {
            return false;
        }
        return value <= 3u || (value & 0x80u) == 0x80u;
    }
    if (dev_id == ASUS_WMI_DEVID_GPU_MUX ||
        dev_id == ASUS_WMI_DEVID_GPU_MUX_VIVO ||
        dev_id == ASUS_WMI_DEVID_DGPU) {
        return value <= 1u;
    }
    return false;
}

static inline bool asus_wmi_method_allowed(uint32_t method_id)
{
    switch (method_id) {
    case ASUS_WMI_METHODID_INIT:
    case ASUS_WMI_METHODID_DSTS:
    case ASUS_WMI_METHODID_DCTS:
    case ASUS_WMI_METHODID_DEVS:
        return true;
    default:
        return false;
    }
}

#endif /* ASUSWMI_IDS_H */
