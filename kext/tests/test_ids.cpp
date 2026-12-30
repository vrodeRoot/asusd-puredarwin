#include "../AsusWMIIds.h"

#include <cassert>
#include <cstdio>

int main()
{
    /* Charge limit: only 40..100 is valid. */
    assert(!asus_wmi_charge_limit_valid(0));
    assert(!asus_wmi_charge_limit_valid(39));
    assert(asus_wmi_charge_limit_valid(40));
    assert(asus_wmi_charge_limit_valid(80));
    assert(asus_wmi_charge_limit_valid(100));
    assert(!asus_wmi_charge_limit_valid(101));
    assert(!asus_wmi_charge_limit_valid(0xFFFFFFFFu));

    /* Profiles: only Balanced/Performance/Quiet. */
    assert(asus_wmi_profile_valid(ASUS_WMI_PROFILE_BALANCED));
    assert(asus_wmi_profile_valid(ASUS_WMI_PROFILE_PERFORMANCE));
    assert(asus_wmi_profile_valid(ASUS_WMI_PROFILE_QUIET));
    assert(!asus_wmi_profile_valid(3));
    assert(!asus_wmi_profile_valid(4));
    assert(!asus_wmi_profile_valid(0xFFFFFFFFu));

    /* Whitelisted controls. */
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_RSOC));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_THERMAL_CTRL));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_CPU_FAN_CTRL));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_GPU_MUX));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_BRIGHTNESS));
    assert(asus_wmi_dev_allowed(ASUS_WMI_DEVID_KBD_BACKLIGHT));

    /* Writes are limited to battery and platform profile. */
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_RSOC));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_KBD_BACKLIGHT));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_GPU_MUX));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_GPU_MUX_VIVO));
    assert(asus_wmi_dev_writable(ASUS_WMI_DEVID_DGPU));
    assert(!asus_wmi_dev_writable(ASUS_WMI_DEVID_CPU_FAN_CTRL));
    assert(!asus_wmi_dev_writable(ASUS_WMI_DEVID_GPU_FAN_CTRL));
    assert(!asus_wmi_dev_writable(ASUS_WMI_DEVID_GPU_MODE));
    assert(!asus_wmi_dev_writable(ASUS_WMI_DEVID_BACKLIGHT));
    assert(!asus_wmi_dev_writable(0x00110024)); /* fan curve */
    assert(!asus_wmi_dev_writable(0x001200A0)); /* PPT */
    assert(!asus_wmi_dev_allowed(0));
    assert(!asus_wmi_dev_allowed(0x00110024));
    assert(!asus_wmi_dev_allowed(0x00110025));
    assert(!asus_wmi_dev_allowed(0x001200A0));

    /* Only known WMNB methods are allowed. */
    assert(asus_wmi_method_allowed(ASUS_WMI_METHODID_INIT));
    assert(asus_wmi_method_allowed(ASUS_WMI_METHODID_DSTS));
    assert(asus_wmi_method_allowed(ASUS_WMI_METHODID_DCTS));
    assert(asus_wmi_method_allowed(ASUS_WMI_METHODID_DEVS));
    assert(!asus_wmi_method_allowed(0));
    assert(!asus_wmi_method_allowed(0x5353454C));

    /* Value validation is per-DevID. */
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_RSOC, 80));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_RSOC, 39));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_RSOC, 101));
    assert(asus_wmi_value_valid_for_dev(
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY, ASUS_WMI_PROFILE_QUIET));
    assert(!asus_wmi_value_valid_for_dev(
        ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY, 3));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_CPU_FAN_CTRL, 1));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_KBD_BACKLIGHT, 0));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_KBD_BACKLIGHT, 3));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_KBD_BACKLIGHT, 4));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_GPU_MUX, 0));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_GPU_MUX, 1));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_GPU_MUX, 2));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_GPU_MUX_VIVO, 1));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_GPU_MUX_VIVO, 2));
    assert(asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_DGPU, 1));
    assert(!asus_wmi_value_valid_for_dev(ASUS_WMI_DEVID_DGPU, 2));

    std::puts("AsusWMIIds tests passed");
    return 0;
}
