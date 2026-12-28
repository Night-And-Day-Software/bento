#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void bento_println(int64_t value) {
    printf("%" PRId64 "\n", value);
}

void bento_print_boolean(int64_t value) {
    puts(value ? "true" : "false");
}

char *bento_clone(const char *source) {
    size_t size = strlen(source) + 1;
    char *copy = malloc(size);
    if (!copy) abort();
    return memcpy(copy, source, size);
}

void bento_drop(char *value) {
    free(value);
}

void bento_print_string(const char *value) {
    puts(value);
}
