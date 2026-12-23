// The Rust functions that Swift calls (src/lib.rs and src/widget.rs).
#include <stddef.h>
#include <stdint.h>

void calma_start(const char *folder);
void calma_focused(void);
uint8_t *calma_call(const uint8_t *request, size_t len, size_t *out_len);
void calma_free(uint8_t *answer, size_t len);
