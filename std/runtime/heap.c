// Private allocation ABI for generated strings and containers. Never install
// these functions as the process allocator: C imports own their own buffers.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(__linux__) && defined(__x86_64__) && !defined(__ILP32__) && !defined(BT_LEGACY_SEED)
#include <stdatomic.h>

// Linux x86-64 syscall ABI. Anonymous mappings are zero-initialized.
static void *heap_map(size_t bytes) {
    register long flags __asm__("r10") = 0x22; // MAP_PRIVATE | MAP_ANONYMOUS
    register long fd __asm__("r8") = -1;
    register long offset __asm__("r9") = 0;
    long result;
    __asm__ volatile("syscall" : "=a"(result)
        : "a"(9), "D"(0L), "S"(bytes), "d"(3L), "r"(flags), "r"(fd), "r"(offset)
        : "rcx", "r11", "memory", "cc");
    return result < 0 ? NULL : (void *)result;
}

static void heap_unmap(void *base, size_t bytes) {
    long result;
    __asm__ volatile("syscall" : "=a"(result)
        : "a"(11), "D"(base), "S"(bytes) : "rcx", "r11", "memory", "cc");
    if (result != 0) abort();
}

// 16-byte aligned blocks. A null owner identifies a dedicated large mapping.
// Slabs have a bump cursor and reuse returned blocks before advancing it.
enum { SLAB_BYTES = 65536, CLASSES = 10 };
typedef struct Slab Slab;
typedef struct Block {
    Slab *owner;
    union { size_t capacity; struct Block *next; };
} Block;
struct Slab {
    Slab *prev, *next;
    Block *returned;
    size_t cursor, live, bin;
};
_Static_assert(sizeof(Slab) % 16 == 0 && sizeof(Block) == 16, "heap alignment");

static Slab *available[CLASSES];
static atomic_flag heap_lock = ATOMIC_FLAG_INIT;
static void lock_heap(void) {
    while (atomic_flag_test_and_set_explicit(&heap_lock, memory_order_acquire))
        __asm__ volatile("pause");
}
static void unlock_heap(void) {
    atomic_flag_clear_explicit(&heap_lock, memory_order_release);
}
static void insert_slab(Slab *s) {
    s->prev = NULL;
    s->next = available[s->bin];
    if (s->next) s->next->prev = s;
    available[s->bin] = s;
}
static void remove_slab(Slab *s) {
    if (s->prev) s->prev->next = s->next;
    else available[s->bin] = s->next;
    if (s->next) s->next->prev = s->prev;
}

void *bt_heap_malloc(size_t size) {
    if (size > PTRDIFF_MAX - sizeof(Block)) return NULL;
    size_t stride = 32, bin = 0;
    while (size + sizeof(Block) > stride && bin < CLASSES) {
        stride *= 2;
        bin++;
    }
    if (bin == CLASSES) {
        Block *block = heap_map(size + sizeof(Block));
        if (!block) return NULL;
        block->owner = NULL;
        block->capacity = size;
        return block + 1;
    }

    lock_heap();
    Slab *s = available[bin];
    if (!s) {
        s = heap_map(SLAB_BYTES);
        if (!s) { unlock_heap(); return NULL; }
        s->bin = bin;
        s->cursor = sizeof(Slab);
        insert_slab(s);
    }
    Block *block = s->returned;
    if (block) s->returned = block->next;
    else {
        block = (Block *)((unsigned char *)s + s->cursor);
        s->cursor += stride;
    }
    s->live++;
    if (!s->returned && s->cursor + stride > SLAB_BYTES) remove_slab(s);
    unlock_heap();
    block->owner = s;
    block->capacity = stride - sizeof(Block);
    return block + 1;
}

void bt_heap_free(void *ptr) {
    if (!ptr) return;
    Block *block = (Block *)ptr - 1;
    Slab *s = block->owner;
    if (!s) {
        heap_unmap(block, sizeof(Block) + block->capacity);
        return;
    }
    lock_heap();
    if (!s->returned && s->cursor + sizeof(Block) + block->capacity > SLAB_BYTES)
        insert_slab(s);
    block->next = s->returned;
    s->returned = block;
    if (--s->live == 0) {
        remove_slab(s);
        unlock_heap();
        heap_unmap(s, SLAB_BYTES);
    } else unlock_heap();
}

void *bt_heap_realloc(void *ptr, size_t size) {
    if (!ptr) return bt_heap_malloc(size);
    if (!size) { bt_heap_free(ptr); return NULL; }
    size_t capacity = ((Block *)ptr - 1)->capacity;
    if (size <= capacity) return ptr;
    void *next = bt_heap_malloc(size);
    if (!next) return NULL;
    memcpy(next, ptr, capacity);
    bt_heap_free(ptr);
    return next;
}
#else
void *bt_heap_malloc(size_t size) { return malloc(size); }
void *bt_heap_realloc(void *ptr, size_t size) { return realloc(ptr, size); }
void bt_heap_free(void *ptr) { free(ptr); }
#endif

char *bt_heap_strdup(const char *text) {
    size_t bytes = strlen(text) + 1;
    char *copy = bt_heap_malloc(bytes);
    if (!copy) abort();
    return memcpy(copy, text, bytes);
}
