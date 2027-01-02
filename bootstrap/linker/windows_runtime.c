// MSVC supplies the CRT startup, imports and ASLR metadata when building Parcel.
// The standalone linker fills these file-backed sections before execution.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <string.h>
#include <fcntl.h>
#include <io.h>
#include <limits.h>

#pragma section(".pcode", read, execute)
#pragma section(".pdata2", read, write)
#pragma section(".pmeta", read, write)
__declspec(allocate(".pcode")) __declspec(align(16))
unsigned char parcel_code[16 * 1024 * 1024] = {1};
__declspec(allocate(".pdata2")) __declspec(align(16))
unsigned char parcel_data[4 * 1024 * 1024] = {1};
__declspec(allocate(".pmeta")) volatile uint32_t parcel_fixups[65536] = {1};
__declspec(allocate(".pmeta")) volatile uint32_t parcel_entry = 0;
extern IMAGE_DOS_HEADER __ImageBase;

int64_t parcel_write(int fd, const unsigned char *data, size_t count) {
    size_t done = 0;
    while (done < count) {
        size_t left = count - done;
        int n = _write(fd, data + done, left > INT_MAX ? INT_MAX : (unsigned)left);
        if (n <= 0) return done ? (int64_t)done : -1;
        done += n;
    }
    return (int64_t)done;
}

int main(int argc, char **argv) {
    uintptr_t base = (uintptr_t)&__ImageBase;
    uintptr_t code = (uintptr_t)parcel_code - base;
    uintptr_t data = (uintptr_t)parcel_data - base;
    uint32_t entry = parcel_entry, count = parcel_fixups[0];
    if (entry < code || entry - code >= sizeof parcel_code || count >= 65536) return 1;
    for (uint32_t i = 1; i <= count; ++i) {
        uint32_t rva = parcel_fixups[i];
        if (rva < data || rva - data > sizeof parcel_data - sizeof(uint64_t)) return 1;
        unsigned char *slot = (unsigned char *)(base + rva);
        uint64_t address;
        memcpy(&address, slot, sizeof address);
        address += base;
        memcpy(slot, &address, sizeof address);
    }
    _setmode(1, _O_BINARY);
    _setmode(2, _O_BINARY);
    typedef int (*ParcelMain)(int, char **);
    return ((ParcelMain)(base + entry))(argc, argv);
}
