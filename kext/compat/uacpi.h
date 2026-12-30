/*
 * Minimal uACPI declarations for AsusWMI.kext.
 *
 * PureDarwin's PDACPIPlatform.kext embeds uACPI and exports its C API to the
 * kernel collection, but its IOACPIPlatformExpert does not publish
 * IOACPIPlatformDevice nodes.  The Darwin driver therefore binds the platform
 * expert and evaluates WMNB/IANE through these functions.  The declarations
 * mirror the ABI of the uACPI headers used by PDACPIPlatform.
 */
#ifndef ASUSWMI_COMPAT_UACPI_H
#define ASUSWMI_COMPAT_UACPI_H

#include <stdint.h>
#include <stddef.h>

extern "C" {

typedef uint8_t uacpi_u8;
typedef uint64_t uacpi_u64;
typedef size_t uacpi_size;

typedef struct uacpi_namespace_node uacpi_namespace_node;
typedef struct uacpi_object uacpi_object;

typedef struct uacpi_data_view {
    union {
        uacpi_u8 *bytes;
        const uacpi_u8 *const_bytes;
        void *data;
        const void *const_data;
    };
    uacpi_size length;
} uacpi_data_view;

typedef struct uacpi_object_array {
    uacpi_object **objects;
    uacpi_size count;
} uacpi_object_array;

typedef struct uacpi_id_string {
    uint32_t size;
    char *value;
} uacpi_id_string;

typedef enum uacpi_iteration_decision {
    UACPI_ITERATION_DECISION_CONTINUE = 0,
    UACPI_ITERATION_DECISION_BREAK = 1,
    UACPI_ITERATION_DECISION_NEXT_PEER = 2,
} uacpi_iteration_decision;

typedef uacpi_iteration_decision (*uacpi_iteration_callback)(
    void *user, uacpi_namespace_node *node, uint32_t node_depth);

int uacpi_eval_integer(uacpi_namespace_node *parent, const char *path,
                       const uacpi_object_array *args, uacpi_u64 *out_value);
uacpi_object *uacpi_object_create_integer(uacpi_u64 value);
uacpi_object *uacpi_object_create_buffer(uacpi_data_view view);
void uacpi_object_unref(uacpi_object *obj);

int uacpi_eval_uid(uacpi_namespace_node *node, uacpi_id_string **out_uid);
void uacpi_free_id_string(uacpi_id_string *id);
int uacpi_find_devices_at(uacpi_namespace_node *parent,
                          const char *const *hids,
                          uacpi_iteration_callback cb, void *user);
uacpi_namespace_node *uacpi_namespace_root(void);

}

#endif /* ASUSWMI_COMPAT_UACPI_H */
