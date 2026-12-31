/*
 * pd-brightness: minimal PureDarwin user-space client for PDBacklight.kext.
 *
 * Selector contract (shared with PDBacklightUserClient.cpp):
 *   0 GetInfo   -> scalar out [percent, raw, min, max]
 *   1 SetPercent <- scalar in [percent 0..100], scalar out [actual percent]
 */

typedef unsigned int uint32_t;
typedef unsigned long long uint64_t;
typedef unsigned long usize;

extern unsigned int mach_task_self_;
extern long write(int fd, const void *buffer, usize count);

extern void *IOServiceMatching(const char *name);
extern uint32_t IOServiceGetMatchingService(uint32_t mainPort, void *matching);
extern int IOServiceOpen(uint32_t service, uint32_t owningTask, uint32_t type,
                         uint32_t *connection);
extern int IOServiceClose(uint32_t connection);
extern int IOObjectRelease(uint32_t object);
extern int IOConnectCallMethod(uint32_t connection, uint32_t selector,
                               const uint64_t *input, uint32_t inputCnt,
                               const void *inputStruct, usize inputStructCnt,
                               uint64_t *output, uint32_t *outputCnt,
                               void *outputStruct, usize *outputStructCnt);

static const uint32_t kIOReturnNotPrivileged = 0xE00002C1u;

static usize string_length(const char *text)
{
    usize length = 0;
    while (text[length] != 0) {
        length++;
    }
    return length;
}

static int string_equal(const char *left, const char *right)
{
    while (*left != 0 && *left == *right) {
        left++;
        right++;
    }
    return *left == *right;
}

static void write_all(int fd, const char *text)
{
    (void)write(fd, text, string_length(text));
}

static void write_uint(int fd, uint32_t value)
{
    char buffer[16];
    usize used = 0;
    if (value == 0) {
        buffer[used++] = '0';
    } else {
        char reverse[16];
        usize count = 0;
        while (value > 0) {
            reverse[count++] = (char)('0' + (value % 10));
            value /= 10;
        }
        while (count > 0) {
            buffer[used++] = reverse[--count];
        }
    }
    buffer[used++] = '\n';
    (void)write(fd, buffer, used);
}

static void write_hex_u32(int fd, uint32_t value)
{
    static const char digits[] = "0123456789abcdef";
    char buffer[10];
    buffer[0] = '0';
    buffer[1] = 'x';
    for (uint32_t i = 0; i < 8; i++) {
        buffer[2 + i] = digits[(value >> (28 - i * 4)) & 0xFu];
    }
    (void)write(fd, buffer, sizeof(buffer));
}

static void print_io_error(const char *what, int rc)
{
    write_all(2, "pd-brightness: ");
    write_all(2, what);
    write_all(2, " failed: ");
    write_hex_u32(2, (uint32_t)rc);
    write_all(2, "\n");
}

static void print_usage(int fd)
{
    write_all(fd,
        "usage: pd-brightness get\n"
        "       pd-brightness set <0-100>\n"
        "       pd-brightness up\n"
        "       pd-brightness down\n");
}

static int parse_percent(const char *text, uint32_t *out)
{
    if (!text || text[0] == 0) {
        return 0;
    }
    uint32_t value = 0;
    for (const char *cursor = text; *cursor != 0; cursor++) {
        char c = *cursor;
        if (c < '0' || c > '9') {
            return 0;
        }
        value = value * 10 + (uint32_t)(c - '0');
        if (value > 100) {
            return 0;
        }
    }
    *out = value;
    return 1;
}

static int open_backlight(uint32_t *connection)
{
    void *matching = IOServiceMatching("PDBacklight");
    if (!matching) {
        write_all(2, "pd-brightness: IOServiceMatching failed\n");
        return 0;
    }
    uint32_t service = IOServiceGetMatchingService(0, matching);
    if (service == 0) {
        write_all(2,
            "pd-brightness: PDBacklight service not found (is PDBacklight.kext loaded?)\n");
        return 0;
    }
    uint32_t conn = 0;
    int rc = IOServiceOpen(service, mach_task_self_, 0, &conn);
    (void)IOObjectRelease(service);
    if (rc != 0 || conn == 0) {
        print_io_error("IOServiceOpen", rc);
        return 0;
    }
    *connection = conn;
    return 1;
}

static int get_percent(uint32_t conn, uint32_t *out)
{
    uint64_t output[4] = { 0, 0, 0, 0 };
    uint32_t outputCount = 4;
    int rc = IOConnectCallMethod(conn, 0, 0, 0, 0, 0,
                                 output, &outputCount, 0, 0);
    if (rc != 0) {
        print_io_error("get brightness", rc);
        return 0;
    }
    if (outputCount < 1 || output[0] > 100) {
        write_all(2, "pd-brightness: invalid brightness response\n");
        return 0;
    }
    *out = (uint32_t)output[0];
    return 1;
}

static int set_percent(uint32_t conn, uint32_t percent, uint32_t *actual)
{
    uint64_t input[1] = { (uint64_t)percent };
    uint64_t output[1] = { 0 };
    uint32_t outputCount = 1;
    int rc = IOConnectCallMethod(conn, 1, input, 1, 0, 0,
                                 output, &outputCount, 0, 0);
    if (rc != 0) {
        if ((uint32_t)rc == kIOReturnNotPrivileged) {
            write_all(2,
                "pd-brightness: permission denied; run set/up/down as root\n");
        } else {
            print_io_error("set brightness", rc);
        }
        return 0;
    }
    if (outputCount >= 1 && output[0] <= 100) {
        *actual = (uint32_t)output[0];
    } else {
        *actual = percent;
    }
    return 1;
}

int main(int argc, char **argv)
{
    if (argc < 2) {
        print_usage(2);
        return 2;
    }
    if (string_equal(argv[1], "-h") || string_equal(argv[1], "--help")) {
        print_usage(1);
        return 0;
    }

    int isGet = string_equal(argv[1], "get") && argc == 2;
    int isSet = string_equal(argv[1], "set") && argc == 3;
    int isUp = string_equal(argv[1], "up") && argc == 2;
    int isDown = string_equal(argv[1], "down") && argc == 2;
    if (!isGet && !isSet && !isUp && !isDown) {
        print_usage(2);
        return 2;
    }

    uint32_t requested = 0;
    if (isSet && !parse_percent(argv[2], &requested)) {
        write_all(2, "pd-brightness: brightness must be an integer in 0..100\n");
        return 2;
    }

    uint32_t conn = 0;
    if (!open_backlight(&conn)) {
        return 1;
    }

    uint32_t result = 0;
    int ok = 0;
    if (isGet) {
        ok = get_percent(conn, &result);
    } else if (isSet) {
        ok = set_percent(conn, requested, &result);
    } else {
        uint32_t current = 0;
        if (!get_percent(conn, &current)) {
            (void)IOServiceClose(conn);
            return 1;
        }
        uint32_t target = current;
        if (isUp) {
            target = (current >= 90) ? 100 : current + 10;
        } else {
            target = (current <= 10) ? 0 : current - 10;
        }
        ok = set_percent(conn, target, &result);
    }
    (void)IOServiceClose(conn);

    if (!ok) {
        return 1;
    }
    write_uint(1, result);
    return 0;
}
