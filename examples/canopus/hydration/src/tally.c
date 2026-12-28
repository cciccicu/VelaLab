#include "tally.h"

/* The Supervisor resolves read-only files from the active bundle first.
 * Keep user state under a different name so updates never shadow it. */
int32_t load_tally(const struct canopus_context_v1 *ctx, struct tally *value)
{
    const struct canopus_fs_obj *fs = ctx->fs;
    if (!fs) return CANOPUS_SVC_ERR_UNSUPPORTED;
    int32_t fd = fs->open(ctx, "goal.txt", CANOPUS_FS_READ);
    if (fd < 0) return fd;
    char goal;
    int32_t n = fs->read(ctx, fd, &goal, 1);
    fs->close(ctx, fd);
    if (n != 1 || goal < '1' || goal > '9') return CANOPUS_SVC_ERR_IO;
    value->goal = (uint8_t)(goal - '0');
    value->cups = 0;
    fd = fs->open(ctx, "cups", CANOPUS_FS_READ);
    if (fd == CANOPUS_SVC_ERR_NOTFOUND) return 0;
    if (fd < 0) return fd;
    n = fs->read(ctx, fd, &value->cups, 1);
    fs->close(ctx, fd);
    return n == 1 && value->cups <= LIMIT ? 0 : CANOPUS_SVC_ERR_IO;
}

int32_t save_tally(const struct canopus_context_v1 *ctx, const struct tally *value)
{
    const struct canopus_fs_obj *fs = ctx->fs;
    int32_t fd = fs->open(ctx, "cups", CANOPUS_FS_WRITE);
    if (fd < 0) return fd;
    int32_t n = fs->write(ctx, fd, &value->cups, 1);
    int32_t rc = fs->close(ctx, fd);
    return n == 1 ? rc : CANOPUS_SVC_ERR_IO;
}

void format_tally(char out[8], struct tally value)
{
    unsigned i = 0;
    if (value.cups >= 10) out[i++] = (char)('0' + value.cups / 10);
    out[i++] = (char)('0' + value.cups % 10);
    out[i++] = ' ';
    out[i++] = '/';
    out[i++] = ' ';
    out[i++] = (char)('0' + value.goal);
    out[i] = 0;
}
