/* A target UI module with no external resources. The module's own data
 * file is created only when the user changes the count. */
#include "canopus_module_entry.h"
#include "canopus_ui.h"
#include <stddef.h>

enum { ADD = 1, RESET, MAX_SETS = 99 };
static uint8_t sets;
static const char title[] = "训练计数";

static int32_t show(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui,
                    int unsaved)
{
    const char value[] = {(char)('0' + sets / 10), (char)('0' + sets % 10), 0};
    struct canopus_ui_navigation_page_props_v1 page = {sizeof(page), title, sizeof(title) - 1};
    struct canopus_ui_status_row_props_v1 status = {
        sizeof(status), unsaved ? "未保存" : "已完成",
        unsaved ? sizeof("未保存") - 1 : sizeof("已完成") - 1, value, 2
    };
    struct canopus_ui_action_row_props_v1 add = {
        sizeof(add), "完成一组", sizeof("完成一组") - 1, "", 0, ADD, sets < MAX_SETS
    };
    struct canopus_ui_action_row_props_v1 reset = {
        sizeof(reset), "重新计数", sizeof("重新计数") - 1, "", 0, RESET, sets != 0
    };
    struct canopus_ui_tree_v1 *tree = 0;
    int32_t rc = ctx->ui->tree_begin(ui, &tree);
    if (rc) return rc;
    rc = ctx->ui->navigation_page(tree, 1, &page);
    if (!rc) rc = ctx->ui->status_row(tree, 2, &status);
    if (!rc) rc = ctx->ui->action_row(tree, 3, &add);
    if (!rc) rc = ctx->ui->action_row(tree, 4, &reset);
    if (!rc) rc = ctx->ui->end(tree);
    if (!rc) return ctx->ui->tree_commit(tree);
    ctx->ui->tree_abort(tree);
    return rc;
}

static int32_t on_open(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui,
                       void *data)
{
    (void)data;
    int32_t fd = ctx->fs->open(ctx, "sets", CANOPUS_FS_READ);
    if (fd == CANOPUS_SVC_ERR_NOTFOUND) {
        sets = 0;
    } else {
        if (fd < 0) return fd;
        uint8_t value;
        int32_t n = ctx->fs->read(ctx, fd, &value, 1);
        int32_t closed = ctx->fs->close(ctx, fd);
        if (n != 1 || closed || value > MAX_SETS) return CANOPUS_SVC_ERR_IO;
        sets = value;
    }
    return show(ctx, ui, 0);
}

static int32_t on_event(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui,
                        const struct canopus_ui_event_v1 *event, void *data)
{
    (void)data;
    if (!event || event->type != CANOPUS_UI_EVENT_ACTIVATE) return CANOPUS_UI_OK;
    uint8_t value;
    if (event->event_id == ADD && sets < MAX_SETS) value = sets + 1;
    else if (event->event_id == RESET && sets) value = 0;
    else return CANOPUS_UI_ERR_ARGUMENT;

    int32_t fd = ctx->fs->open(ctx, "sets", CANOPUS_FS_WRITE);
    if (fd < 0) return show(ctx, ui, 1);
    int32_t n = ctx->fs->write(ctx, fd, &value, 1);
    int32_t closed = ctx->fs->close(ctx, fd);
    if (n != 1 || closed) return show(ctx, ui, 1);
    sets = value;
    return show(ctx, ui, 0);
}

static int32_t prepare(const struct canopus_context_v1 *ctx)
{
    if (!ctx || ctx->struct_size < offsetof(struct canopus_context_v1, ui) + sizeof(ctx->ui)
        || !ctx->ui || !ctx->fs) return CANOPUS_SVC_ERR_UNSUPPORTED;
    return 0;
}

static int32_t activate(const struct canopus_context_v1 *ctx)
{
    const struct canopus_ui_entry_v1 entry = {
        sizeof(entry), title, on_open, on_event, 0, 0, 0, 0, 0, 0
    };
    return ctx->ui->set_entry(ctx, &entry);
}

static int32_t close_page(const struct canopus_context_v1 *ctx)
{
    return ctx->ui->set_entry(ctx, 0);
}

static int32_t query(struct canopus_status_writer_v1 *writer) { (void)writer; return 0; }

static const struct canopus_module_descriptor_v1 descriptor = {
    sizeof(descriptor), CANOPUS_ABI_MAJOR, CANOPUS_ABI_MINOR, 0,
    "lab_counter", "1.0.0", "counter-1", CANOPUS_TARGET_ID,
    prepare, activate, close_page, close_page, query, 0, 0
};
CANOPUS_MODULE_ENTRY(descriptor)
