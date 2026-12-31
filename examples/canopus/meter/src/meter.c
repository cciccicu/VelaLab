/* The counter is private to this module. Both manifests use the same source. */
#include "canopus_module_entry.h"

/* The SDK entry header selects the loader and supplies the exact target ID
 * for target builds. Portable builds have no firmware-specific header. */
#ifdef CANOPUS_TARGET_ID
#define METER_TARGET CANOPUS_TARGET_ID
#else
#define METER_TARGET "portable-thumbv8m"
#endif

static int32_t ready(const struct canopus_context_v1 *ctx)
{
    return canopus_services_has(ctx, CANOPUS_SVC_FS, 1) ? 0 : -1;
}

static int32_t count_start(const struct canopus_context_v1 *ctx)
{
    const struct canopus_services_v1 *svc = ctx->services;
    uint32_t n = 0;
    int32_t fd = svc->fs_open(ctx, "starts", CANOPUS_FS_READ);
    if (fd >= 0) {
        int32_t read = svc->fs_read(ctx, fd, &n, sizeof(n));
        svc->fs_close(ctx, fd);
        if (read != (int32_t)sizeof(n)) return -2;
    }
    n++;
    fd = svc->fs_open(ctx, "starts", CANOPUS_FS_WRITE);
    if (fd < 0) return -3;
    int32_t written = svc->fs_write(ctx, fd, &n, sizeof(n));
    int32_t closed = svc->fs_close(ctx, fd);
    if (written != (int32_t)sizeof(n) || closed < 0) return -4;
    if (canopus_services_has(ctx, CANOPUS_SVC_LOG, 1))
        svc->log_write(ctx, CANOPUS_LOG_INFO, "lab_meter: start recorded");
    return 0;
}

static int32_t finish(const struct canopus_context_v1 *ctx) { (void)ctx; return 0; }
static int32_t query(struct canopus_status_writer_v1 *w) { (void)w; return 0; }

static const struct canopus_module_descriptor_v1 meter = {
    sizeof(meter), CANOPUS_ABI_MAJOR, CANOPUS_ABI_MINOR, 0,
    "lab_meter", "1.0.0", "meter", METER_TARGET,
    ready, count_start, finish, finish, query, 0, 0,
};
CANOPUS_MODULE_ENTRY(meter)
