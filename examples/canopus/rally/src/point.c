#include <stdint.h>

/* The Rust scoreboard stores one unsigned byte per team, left first. */
uint32_t rally_point(uint32_t side)
{
    return side == 1 ? 1u : (1u << 8);
}
