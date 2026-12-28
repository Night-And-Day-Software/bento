// Wrap the real runtime to distinguish a clone from the original even when
// both strings have identical contents or malloc reuses an address.
#define bento_clone runtime_clone
#define bento_drop runtime_drop
#include "io.c"
#undef bento_clone
#undef bento_drop

static char *live[32];
static unsigned next;

char *bento_clone(const char *source) {
    if (next == 32) abort();
    char *copy = runtime_clone(source);
    live[next] = copy;
    fprintf(stderr, "+%u %s\n", next++, copy);
    return copy;
}

void bento_drop(char *value) {
    for (unsigned i = 0; i < next; ++i) {
        if (live[i] && live[i] == value) {
            fprintf(stderr, "-%u %s\n", i, value);
            live[i] = NULL;
            runtime_drop(value);
            return;
        }
    }
    abort();
}
