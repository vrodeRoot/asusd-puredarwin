/*
 * Minimal uACPI declarations for PDBacklight.kext.
 *
 * PureDarwin's PDACPIPlatform.kext embeds uACPI and exports its C API to the
 * kernel collection, but its platform expert does not publish
 * IOACPIPlatformDevice nodes.  PDBacklight binds the platform expert and
 * evaluates _BCL/_BQC/_BCM through these functions.  The declarations mirror
 * the ABI of the uACPI headers used by PDACPIPlatform.
 */
#ifndef PDBACKLIGHT_COMPAT_UACPI_H
#define PDBACKLIGHT_COMPAT_UACPI_H

#include <stdint.h>
#include <stddef.h>

extern "C" {

typedef uint8_t uacpi_u8;
typedef uint32_t uacpi_u32;
typedef uint64_t uacpi_u64;
typedef size_t uacpi_size;
typedef char uacpi_char;

typedef struct uacpi_namespace_node uacpi_namespace_node;
typedef struct uacpi_object uacpi_object;
typedef int uacpi_status;

typedef union uacpi_object_name {
    uacpi_char text[4];
    uacpi_u32 id;
} uacpi_object_name;

typedef struct uacpi_object_array {
    uacpi_object **objects;
    uacpi_size count;
} uacpi_object_array;

typedef enum uacpi_iteration_decision {
    UACPI_ITERATION_DECISION_CONTINUE = 0,
    UACPI_ITERATION_DECISION_BREAK = 1,
    UACPI_ITERATION_DECISION_NEXT_PEER = 2,
} uacpi_iteration_decision;

typedef uacpi_iteration_decision (*uacpi_iteration_callback)(
    void *user, uacpi_namespace_node *node, uacpi_u32 node_depth);

typedef enum uacpi_init_level {
    UACPI_INIT_LEVEL_EARLY = 0,
    UACPI_INIT_LEVEL_SUBSYSTEM_INITIALIZED = 1,
    UACPI_INIT_LEVEL_NAMESPACE_LOADED = 2,
    UACPI_INIT_LEVEL_NAMESPACE_INITIALIZED = 3,
} uacpi_init_level;

#define UACPI_STATUS_OK 0
#define UACPI_OBJECT_DEVICE_BIT (1u << 6)
#define UACPI_MAX_DEPTH_ANY 0xFFFFFFFFu

uacpi_init_level uacpi_get_current_init_level(void);
uacpi_namespace_node *uacpi_namespace_root(void);
uacpi_status uacpi_namespace_for_each_child(
    uacpi_namespace_node *parent, uacpi_iteration_callback descending_callback,
    uacpi_iteration_callback ascending_callback, uint32_t type_mask,
    uacpi_u32 max_depth, void *user);
uacpi_object_name uacpi_namespace_node_name(
    const uacpi_namespace_node *node);
uacpi_status uacpi_namespace_node_find(
    uacpi_namespace_node *parent, const char *path,
    uacpi_namespace_node **out_node);

uacpi_status uacpi_eval_integer(uacpi_namespace_node *parent, const char *path,
                                const uacpi_object_array *args,
                                uacpi_u64 *out_value);
uacpi_status uacpi_eval_package(uacpi_namespace_node *parent, const char *path,
                                const uacpi_object_array *args,
                                uacpi_object **ret);
uacpi_status uacpi_execute(uacpi_namespace_node *parent, const char *path,
                           const uacpi_object_array *args);
uacpi_object *uacpi_object_create_integer(uacpi_u64 value);
uacpi_status uacpi_object_get_integer(uacpi_object *obj, uacpi_u64 *out);
uacpi_status uacpi_object_get_package(uacpi_object *obj,
                                      uacpi_object_array *out);
void uacpi_object_unref(uacpi_object *obj);

}

#endif /* PDBACKLIGHT_COMPAT_UACPI_H */
