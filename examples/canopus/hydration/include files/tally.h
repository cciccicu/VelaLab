#pragma once
#include "canopus_services.h"

struct tally {
    uint8_t cups;
    uint8_t goal;
};

int32_t load_tally(const struct canopus_context_v1 *ctx, struct tally *value);
int32_t save_tally(const struct canopus_context_v1 *ctx, const struct tally *value);
void format_tally(char out[8], struct tally value);
