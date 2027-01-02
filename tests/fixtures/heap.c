#include "../../std/runtime/heap.c"
#include <assert.h>

// Exercise every size class, filling several slabs and reusing holes in
// non-LIFO order. Keep neighboring allocations alive through each resize.
int main(void) {
    unsigned char *blocks[5032];
    for (size_t n = 1; n <= 16384; n *= 2) {
        size_t count = 5000 / n + 32;
        for (size_t i = 0; i < count; ++i) {
            blocks[i] = bt_heap_realloc(NULL, n);
            assert(blocks[i] && (uintptr_t)blocks[i] % 16 == 0);
            memset(blocks[i], (unsigned char)i, n);
        }
        for (size_t i = 0; i < count; i += 2) bt_heap_free(blocks[i]);
        for (size_t i = 0; i < count; i += 2) {
            blocks[i] = bt_heap_malloc(n);
            assert(blocks[i]);
            memset(blocks[i], (unsigned char)i, n);
        }
        for (size_t i = 0; i < count; ++i) {
            assert(!bt_heap_realloc(blocks[i], SIZE_MAX));
            unsigned char *grown = bt_heap_realloc(blocks[i], n * 2 + 32);
            assert(grown);
            for (size_t j = 0; j < n; ++j) assert(grown[j] == (unsigned char)i);
            assert(bt_heap_realloc(grown, n) == grown);
            assert(!bt_heap_realloc(grown, 0));
        }
        for (size_t i = 0; i < CLASSES; ++i) assert(!available[i]);
    }
    bt_heap_free(NULL);
    bt_heap_free(bt_heap_malloc(0));
}
