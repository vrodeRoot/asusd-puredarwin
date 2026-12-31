#include <mach/mach.h>
#include <mach/host_priv.h>
#include <mach/host_special_ports.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define kKextRequestPredicateKey "Kext Request Predicate"
#define kKextRequestArgumentsKey "Kext Request Arguments"
#define kKextRequestPredicateUnload "Unload"
#define kKextRequestArgumentBundleIdentifierKey "CFBundleIdentifier"

extern kern_return_t kext_request(host_priv_t host_priv, uint32_t user_log_flags,
    vm_offset_t request_data, mach_msg_type_number_t request_dataCnt,
    vm_offset_t *response_data, mach_msg_type_number_t *response_dataCnt,
    vm_offset_t *log_data, mach_msg_type_number_t *log_dataCnt, kern_return_t *op_result);

static void put_escaped(char *out, size_t cap, const char *s)
{
    size_t n = strlen(out);
    for (; *s && n + 7 < cap; s++) {
        const char *rep = *s == '&' ? "&amp;" : *s == '<' ? "&lt;" : *s == '>' ? "&gt;" : NULL;
        if (rep) { strcpy(out + n, rep); n += strlen(rep); }
        else out[n++] = *s;
    }
    out[n] = 0;
}

int main(int argc, char **argv)
{
    char request[4096];
    mach_port_t host_priv = MACH_PORT_NULL;
    vm_offset_t response = 0, log = 0;
    mach_msg_type_number_t response_len = 0, log_len = 0;
    kern_return_t op_result = KERN_FAILURE, kr;

    if (argc != 2) {
        fprintf(stderr, "usage: pdkext_unload <bundle-id>\n");
        return 2;
    }
    snprintf(request, sizeof(request),
        "<plist version=\"1.0\"><dict><key>%s</key><string>%s</string><key>%s</key><dict><key>%s</key><string>",
        kKextRequestPredicateKey, kKextRequestPredicateUnload, kKextRequestArgumentsKey, kKextRequestArgumentBundleIdentifierKey);
    put_escaped(request, sizeof(request), argv[1]);
    strncat(request, "</string><key>Terminate IOServices</key><true/></dict></dict></plist>", sizeof(request) - strlen(request) - 1);

    kr = host_get_host_priv_port(mach_host_self(), &host_priv);
    if (kr != KERN_SUCCESS || host_priv == MACH_PORT_NULL) {
        fprintf(stderr, "pdkext_unload: no host privilege port, run as root\n");
        return 1;
    }
    kr = kext_request(host_priv, 0, (vm_offset_t)request, (mach_msg_type_number_t)strlen(request) + 1,
        &response, &response_len, &log, &log_len, &op_result);
    if (kr != KERN_SUCCESS) {
        fprintf(stderr, "pdkext_unload: kext_request failed: %s\n", mach_error_string(kr));
        return 1;
    }
    if (log && log_len)
        fprintf(stderr, "%.*s\n", (int)log_len, (const char *)log);
    if (op_result != KERN_SUCCESS && response && response_len)
        fprintf(stderr, "%.*s\n", (int)response_len, (const char *)response);
    if (response)
        vm_deallocate(mach_task_self(), response, response_len);
    if (log)
        vm_deallocate(mach_task_self(), log, log_len);
    if (op_result != KERN_SUCCESS) {
        fprintf(stderr, "pdkext_unload: the kernel refused %s: 0x%x\n", argv[1], op_result);
        return 1;
    }
    printf("pdkext_unload: unloaded %s\n", argv[1]);
    return 0;
}
