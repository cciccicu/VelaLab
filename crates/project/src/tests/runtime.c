/* Test variant of examples/canopus/hydration/src/page.c. Replace the
 * static descriptor and CANOPUS_MODULE_ENTRY at the end with this code.
 * The descriptor is populated in the constructor, not stored in .rodata.
 */
struct canopus_module_descriptor_v1 canopus_module_descriptor;

__attribute__((constructor))
static void register_water(const struct canopus_context_v1 *ctx)
{
    struct canopus_module_descriptor_v1 *d = &canopus_module_descriptor;
    d->struct_size = sizeof(*d);
    d->abi_major = CANOPUS_ABI_MAJOR;
    d->abi_minor = CANOPUS_ABI_MINOR;
    __builtin_memcpy(d->module_id, "lab_water", sizeof("lab_water"));
    __builtin_memcpy(d->module_version, "1.0.0", sizeof("1.0.0"));
    __builtin_memcpy(d->build_id, "runtime", sizeof("runtime"));
    __builtin_memcpy(d->target_id, CANOPUS_TARGET_ID, sizeof(CANOPUS_TARGET_ID));
    d->prepare = prepare;
    d->activate = activate;
    d->deactivate = close_page;
    d->stop = close_page;
    d->query = query;
    (void)canopus_module_register(ctx, d);
}
