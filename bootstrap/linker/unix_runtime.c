// The linker fills the slots before execution. Only data needs rebasing.
#include <stdint.h>
#include <string.h>
extern unsigned char parcel_code[];
unsigned char parcel_data[4 * 1024 * 1024] __attribute__((aligned(4096))) = {1};
volatile uint32_t parcel_entry = 1, parcel_origin = 1;
volatile uint32_t parcel_fixups[65536] = {1};

int main(int argc, char **argv) {
    uintptr_t base = (uintptr_t)parcel_code - parcel_origin;
    for (uint32_t i = 1; i <= parcel_fixups[0]; ++i) {
        void *slot = (void *)(base + parcel_fixups[i]);
        uintptr_t value;
        memcpy(&value, slot, sizeof value);
        value += base;
        memcpy(slot, &value, sizeof value);
    }
    return ((int (*)(int, char **))(base + parcel_entry))(argc, argv);
}
