/* ABI 2 UI module. No direct platform calls. */
#include "canopus_module_entry.h"
#include "canopus_strings.h"
#include "canopus_ui.h"
#include "tally.h"
#include <stddef.h>

enum { ADD = 1, UNDO, RESET };
static struct tally current;
static int32_t save_error;

static uint32_t len(const char *s)
{
    uint32_t n = 0;
    while (s[n]) n++;
    return n;
}

static const char *tr(const struct canopus_context_v1 *ctx, uint32_t id, const char *fallback)
{
    const char *s = canopus_i18n_tr(ctx, id);
    return s && *s ? s : fallback;
}

static int32_t button(const struct canopus_context_v1 *ctx, struct canopus_ui_tree_v1 *tree,
                      uint32_t event, const char *label, uint32_t enabled)
{
    struct canopus_ui_action_row_props_v1 action = {
        sizeof(action), label, len(label), "", 0, event, enabled
    };
    return ctx->ui->action_row(tree, 10 + event, &action);
}

static int32_t render(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui)
{
    char count[8];
    format_tally(count, current);
    const char *title = tr(ctx, STR_TITLE, "Water log");
    const char *label = save_error ? tr(ctx, STR_UNSAVED, "Not saved")
        : current.cups >= current.goal ? tr(ctx, STR_DONE, "Goal reached")
        : tr(ctx, STR_CUPS, "Cups");
    struct canopus_ui_navigation_page_props_v1 page = { sizeof(page), title, len(title) };
    struct canopus_ui_status_row_props_v1 status = {
        sizeof(status), label, len(label), count, len(count)
    };
    struct canopus_ui_tree_v1 *tree = 0;
    int32_t rc = ctx->ui->tree_begin(ui, &tree);
    if (rc != CANOPUS_UI_OK) return rc;
    rc = ctx->ui->navigation_page(tree, 1, &page);
    if (!rc) rc = ctx->ui->status_row(tree, 2, &status);
    if (!rc) rc = button(ctx, tree, ADD, tr(ctx, STR_ADD, "Add a cup"), current.cups < LIMIT);
    if (!rc) rc = button(ctx, tree, UNDO, tr(ctx, STR_UNDO, "Undo"), current.cups > 0);
    if (!rc) rc = button(ctx, tree, RESET, tr(ctx, STR_RESET, "Reset"), current.cups > 0);
    if (!rc) rc = ctx->ui->end(tree);
    if (!rc) return ctx->ui->tree_commit(tree);
    ctx->ui->tree_abort(tree);
    return rc;
}

static int32_t on_open(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui,
                       void *data)
{
    (void)data;
    /* Re-read on every open. This is also a useful persistence check. */
    int32_t rc = load_tally(ctx, &current);
    save_error = 0;
    return rc ? rc : render(ctx, ui);
}

static int32_t on_event(const struct canopus_context_v1 *ctx, struct canopus_ui_context_v1 *ui,
                        const struct canopus_ui_event_v1 *event, void *data)
{
    (void)data;
    if (!event || event->type != CANOPUS_UI_EVENT_ACTIVATE) return CANOPUS_UI_OK;
    struct tally next = current;
    switch (event->event_id) {
    case ADD:   if (next.cups < LIMIT) next.cups++; break;
    case UNDO:  if (next.cups) next.cups--; break;
    case RESET: next.cups = 0; break;
    default:    return CANOPUS_UI_ERR_ARGUMENT;
    }
    save_error = save_tally(ctx, &next);
    if (!save_error) current = next;
    return render(ctx, ui);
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
        sizeof(entry), "Water log", on_open, on_event, 0, 0, 0, 0, 0, 0
    };
    return canopus_ui_set_localized_entry(ctx, &entry, STR_TITLE);
}

static int32_t close_page(const struct canopus_context_v1 *ctx)
{
    if (!prepare(ctx)) (void)ctx->ui->set_entry(ctx, 0);
    return 0;
}

static int32_t query(struct canopus_status_writer_v1 *writer) { (void)writer; return 0; }

static const struct canopus_module_descriptor_v1 descriptor = {
    sizeof(descriptor), CANOPUS_ABI_MAJOR, CANOPUS_ABI_MINOR, 0,
    "lab_water", "1.0.0", "water-1", CANOPUS_TARGET_ID,
    prepare, activate, close_page, close_page, query, 0, 0
};
CANOPUS_MODULE_ENTRY(descriptor)
