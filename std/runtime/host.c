#include "heap.c"

// Native ABI boundary for std.time, std.process, std.env and std.fs.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <tlhelp32.h>
#include <wchar.h>

int32_t bt_host_pid(void) { return GetCurrentProcessId(); }

int32_t bt_host_parent(void) {
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return 0;
    PROCESSENTRY32W entry = { .dwSize = sizeof(entry) };
    DWORD parent = 0;
    if (Process32FirstW(snapshot, &entry)) {
        do {
            if (entry.th32ProcessID == GetCurrentProcessId()) {
                parent = entry.th32ParentProcessID;
                break;
            }
        } while (Process32NextW(snapshot, &entry));
    }
    CloseHandle(snapshot);
    return parent;
}

int64_t bt_host_time(int32_t elapsed) {
    if (elapsed) {
        LARGE_INTEGER counter, freq;
        if (!QueryPerformanceFrequency(&freq) || !QueryPerformanceCounter(&counter)) return -1;
        return counter.QuadPart / freq.QuadPart * 1000
             + counter.QuadPart % freq.QuadPart * 1000 / freq.QuadPart;
    }
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    ULARGE_INTEGER ticks = { .LowPart = now.dwLowDateTime, .HighPart = now.dwHighDateTime };
    return (int64_t)(ticks.QuadPart / 10000) - 11644473600000LL;
}

int32_t bt_host_sleep(int64_t ms) {
    if (ms < 0 || ms >= INFINITE) return -1;
    int64_t start = bt_host_time(1);
    if (start < 0) return -1;
    do {
        Sleep((DWORD)ms);
        int64_t now = bt_host_time(1);
        if (now < 0) return -1;
        ms -= now - start;
        start = now;
    } while (ms > 0);
    return 0;
}

static wchar_t *wide(const char *text) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, NULL, 0);
    if (!n) return NULL;
    wchar_t *out = malloc(sizeof(wchar_t) * n);
    if (out && !MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, out, n)) {
        free(out);
        return NULL;
    }
    return out;
}

// Quote every argument for the Windows CRT. Double backslashes immediately
// before a literal quote or the closing delimiter.
static wchar_t *command_line(const char **argv) {
    size_t cap = 1;
    for (size_t i = 0; argv[i]; ++i) {
        size_t n = strlen(argv[i]);
        if (n > 131068 || cap > 400000) return NULL;
        cap += 2 * n + 3;
    }
    wchar_t *line = malloc(cap * sizeof(wchar_t)), *out = line;
    if (!line) return NULL;
    for (size_t i = 0; argv[i]; ++i) {
        wchar_t *arg = wide(argv[i]);
        if (!arg) { free(line); return NULL; }
        if (i) *out++ = L' ';
        *out++ = L'"';
        size_t slashes = 0;
        for (wchar_t *p = arg; ; ++p) {
            if (*p == L'\\') { ++slashes; continue; }
            if (!*p || *p == L'"') slashes *= 2;
            while (slashes) { *out++ = L'\\'; --slashes; }
            if (!*p) break;
            if (*p == L'"') *out++ = L'\\';
            *out++ = *p;
        }
        *out++ = L'"';
        free(arg);
    }
    *out = 0;
    return line;
}

static int64_t run_child(const char *path, const char **argv, HANDLE output) {
    wchar_t *program = wide(path), *line = command_line(argv);
    STARTUPINFOW start = { .cb = sizeof(start) };
    if (output) {
        start.dwFlags = STARTF_USESTDHANDLES;
        start.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        start.hStdOutput = output;
        start.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    }
    PROCESS_INFORMATION proc;
    int64_t result = -1;
    if (program && line && CreateProcessW(program, line, NULL, NULL, TRUE, 0,
                                          NULL, NULL, &start, &proc)) {
        DWORD code;
        if (WaitForSingleObject(proc.hProcess, INFINITE) == WAIT_OBJECT_0 &&
            GetExitCodeProcess(proc.hProcess, &code)) result = code;
        CloseHandle(proc.hThread);
        CloseHandle(proc.hProcess);
    }
    free(program);
    free(line);
    return result;
}

int64_t bt_host_run(const char *path, const char **argv) {
    return run_child(path, argv, NULL);
}

int64_t bt_host_bench(const char *path) {
    const char *argv[] = {path, NULL};
    LARGE_INTEGER freq, start, end;
    if (!QueryPerformanceFrequency(&freq) || !QueryPerformanceCounter(&start)) return -1;
    SECURITY_ATTRIBUTES attr = {sizeof(attr), NULL, TRUE};
    HANDLE sink = CreateFileW(L"NUL", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                              &attr, OPEN_EXISTING, 0, NULL);
    if (sink == INVALID_HANDLE_VALUE) return -1;
    int64_t status = run_child(path, argv, sink);
    CloseHandle(sink);
    if (status < 0 || !QueryPerformanceCounter(&end)) return -1;
    if (status) return -1 - status;
    int64_t ticks = end.QuadPart - start.QuadPart;
    return ticks / freq.QuadPart * INT64_C(1000000000)
         + ticks % freq.QuadPart * INT64_C(1000000000) / freq.QuadPart;
}
#else
#include <errno.h>
#include <time.h>
#include <unistd.h>
#include <sys/wait.h>
#include <fcntl.h>

int32_t bt_host_pid(void) { return getpid(); }
int32_t bt_host_parent(void) { return getppid(); }

int64_t bt_host_time(int32_t elapsed) {
    struct timespec now;
    if (clock_gettime(elapsed ? CLOCK_MONOTONIC : CLOCK_REALTIME, &now)) return -1;
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

int32_t bt_host_sleep(int64_t ms) {
    struct timespec duration = { ms / 1000, ms % 1000 * 1000000 };
    return nanosleep(&duration, NULL);
}

static int64_t run_child(const char *path, char **argv, int quiet) {
    pid_t pid = fork();
    if (!pid) {
        if (quiet) {
            int fd = open("/dev/null", O_WRONLY);
            if (fd < 0 || dup2(fd, STDOUT_FILENO) < 0) _exit(127);
            if (fd != STDOUT_FILENO) close(fd);
        }
        execv(path, argv);
        _exit(127);
    }
    if (pid < 0) return -1;
    int status;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) return -1;
    }
    return WIFEXITED(status) ? WEXITSTATUS(status) : -1;
}

int64_t bt_host_run(const char *path, char **argv) {
    return run_child(path, argv, 0);
}

int64_t bt_host_bench(const char *path) {
    char *argv[] = {(char *)path, NULL};
    struct timespec start, end;
    if (clock_gettime(CLOCK_MONOTONIC, &start)) return -1;
    int64_t status = run_child(path, argv, 1);
    if (status < 0 || clock_gettime(CLOCK_MONOTONIC, &end)) return -1;
    if (status) return -1 - status;
    return (end.tv_sec - start.tv_sec) * INT64_C(1000000000) + end.tv_nsec - start.tv_nsec;
}
#endif

#include <stdio.h>
#ifdef _WIN32
#include <direct.h>
#include <io.h>

static char *utf8(const wchar_t *text) {
    if (!text) return NULL;
    int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text, -1, NULL, 0, NULL, NULL);
    if (!n) return NULL;
    char *out = malloc(n);
    if (out && !WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text, -1, out, n, NULL, NULL)) {
        free(out);
        return NULL;
    }
    return out;
}

char *bt_host_env(const char *name) {
    wchar_t *key = wide(name);
    char *out = key ? utf8(_wgetenv(key)) : NULL;
    free(key);
    return out;
}

char *bt_host_cwd(void) {
    wchar_t *path = _wgetcwd(NULL, 0);
    char *out = utf8(path);
    free(path);
    return out;
}

uintptr_t bt_host_open(const char *name, const char *mode) {
    wchar_t *path = wide(name), *flags = wide(mode);
    FILE *file = path && flags ? _wfopen(path, flags) : NULL;
    free(path);
    free(flags);
    return (uintptr_t)file;
}

int32_t bt_host_move(const char *from, const char *to) {
    wchar_t *a = wide(from), *b = wide(to);
    int ok = a && b && MoveFileExW(a, b, MOVEFILE_REPLACE_EXISTING);
    free(a);
    free(b);
    return ok ? 0 : -1;
}

static int path_op(const char *name, int (*op)(const wchar_t *)) {
    wchar_t *path = wide(name);
    int result = path ? op(path) : -1;
    free(path);
    return result;
}

static int exists(const wchar_t *path) { return _waccess(path, 0); }
int32_t bt_host_access(const char *name) { return path_op(name, exists); }
int32_t bt_host_unlink(const char *name) { return path_op(name, _wunlink); }
int32_t bt_host_mkdir(const char *name) { return path_op(name, _wmkdir); }
int32_t bt_host_rmdir(const char *name) { return path_op(name, _wrmdir); }
int32_t bt_host_windows(void) { return 1; }
#else
#include <sys/stat.h>
#if !defined(__linux__) || !defined(__x86_64__) || defined(__ILP32__)
char *bt_host_cwd(void) { return getcwd(NULL, 0); }
#endif
char *bt_host_env(const char *name) {
    const char *value = getenv(name);
    return value ? bt_heap_strdup(value) : NULL;
}
#if defined(__linux__) && defined(__x86_64__) && !defined(__ILP32__)
#define BT_NATIVE_FILES
#include <fcntl.h>
#include <sys/syscall.h>

// Linux x86-64 returns negative errno directly. Never retry close, since
// even an interrupted call releases the descriptor.
static long file_call(long op, long a, long b, long c) {
    long result;
    do {
        __asm__ volatile("syscall" : "=a"(result)
                         : "a"(op), "D"(a), "S"(b), "d"(c)
                         : "rcx", "r11", "memory", "cc");
    } while (result == -EINTR && op != SYS_close);
    return result;
}

char *bt_host_cwd(void) {
    char path[4096];
    long n = file_call(SYS_getcwd, (long)path, sizeof path, 0);
    return n > 0 && path[0] == '/' ? bt_heap_strdup(path) : NULL;
}

// Offset descriptors by one so opening fd 0 cannot look like failure.
uintptr_t bt_host_open(const char *name, const char *mode) {
    int flags = *mode == 'r' ? O_RDONLY : O_WRONLY | O_CREAT |
                (*mode == 'a' ? O_APPEND : O_TRUNC);
    long fd = file_call(SYS_open, (long)name, flags | O_CLOEXEC, 0666);
    return fd < 0 ? 0 : fd + 1;
}

int32_t bt_host_close(uintptr_t file) { return file_call(SYS_close, file - 1, 0, 0); }

int64_t bt_host_read(uintptr_t file, void *data, uintptr_t size) {
    return file_call(SYS_read, file - 1, (long)data, size);
}

int32_t bt_host_write(uintptr_t file, const char *data, uintptr_t size) {
    while (size) {
        long n = file_call(SYS_write, file - 1, (long)data, size);
        if (n <= 0) return -1;
        data += n;
        size -= n;
    }
    return 0;
}

int32_t bt_host_move(const char *from, const char *to) {
    return file_call(SYS_rename, (long)from, (long)to, 0);
}
int32_t bt_host_access(const char *name) { return file_call(SYS_access, (long)name, F_OK, 0); }
int32_t bt_host_unlink(const char *name) { return file_call(SYS_unlink, (long)name, 0, 0); }
int32_t bt_host_mkdir(const char *name) { return file_call(SYS_mkdir, (long)name, 0777, 0); }
int32_t bt_host_rmdir(const char *name) { return file_call(SYS_rmdir, (long)name, 0, 0); }
#else
uintptr_t bt_host_open(const char *name, const char *mode) { return (uintptr_t)fopen(name, mode); }
int32_t bt_host_move(const char *from, const char *to) { return rename(from, to); }
int32_t bt_host_access(const char *name) { return access(name, F_OK); }
int32_t bt_host_unlink(const char *name) { return unlink(name); }
int32_t bt_host_mkdir(const char *name) { return mkdir(name, 0777); }
int32_t bt_host_rmdir(const char *name) { return rmdir(name); }
#endif
int32_t bt_host_windows(void) { return 0; }
#endif

#ifndef BT_NATIVE_FILES
int32_t bt_host_close(uintptr_t file) { return fclose((FILE *)file); }
int64_t bt_host_read(uintptr_t file, void *data, uintptr_t size) {
    size_t count = fread(data, 1, size, (FILE *)file);
    return ferror((FILE *)file) ? -1 : (int64_t)count;
}
int32_t bt_host_write(uintptr_t file, const char *data, uintptr_t size) {
    FILE *stream = (FILE *)file;
    return fwrite(data, 1, size, stream) == size && !ferror(stream) ? 0 : -1;
}
#endif

char *bt_host_part(const char *data, uintptr_t size) {
    if (size == UINTPTR_MAX) return NULL;
    char *out = bt_heap_malloc(size + 1);
    if (out) {
        memcpy(out, data, size);
        out[size] = 0;
    }
    return out;
}

// Filesystem primitives for the standalone module loader. Returned strings
// transfer to Parcel. A directory snapshot owns its entries until release.
#ifndef _WIN32
#include <dirent.h>
#include <stddef.h>
#include <sys/stat.h>
#endif
char *bt_host_canonical(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    wchar_t *full = input ? _wfullpath(NULL, input, 0) : NULL;
    char *out = utf8(full);
    bt_heap_free(input);
    bt_heap_free(full);
    return out;
#elif defined(BT_NATIVE_FILES)
    // O_PATH follows symlinks without reading the target or blocking on FIFOs.
    // Resolve the pinned descriptor, then reject deleted or unreachable names.
    long fd = file_call(SYS_open, (long)name, 010000000 /* O_PATH */ | O_CLOEXEC, 0);
    if (fd < 0) return NULL;
    char link[40];
    char *p = link + sizeof link;
    *--p = 0;
    long number = fd;
    do { *--p = '0' + number % 10; } while ((number /= 10));
    p -= sizeof("/proc/self/fd/") - 1;
    memcpy(p, "/proc/self/fd/", sizeof("/proc/self/fd/") - 1);
    char path[4096];
    long n = file_call(SYS_readlink, (long)p, (long)path, sizeof path);
    int ok = n > 0 && n < (long)sizeof path && path[0] == '/';
    if (ok) {
        path[n] = 0;
        struct stat original, resolved;
        ok = !file_call(SYS_fstat, fd, (long)&original, 0) &&
             !file_call(SYS_stat, (long)path, (long)&resolved, 0) &&
             original.st_dev == resolved.st_dev && original.st_ino == resolved.st_ino;
    }
    file_call(SYS_close, fd, 0, 0);
    return ok ? bt_heap_strdup(path) : NULL;
#else
    return realpath(name, NULL);
#endif
}

int32_t bt_host_link(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    DWORD attr = input ? GetFileAttributesW(input) : INVALID_FILE_ATTRIBUTES;
    bt_heap_free(input);
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
#else
    struct stat info;
#ifdef BT_NATIVE_FILES
    return !file_call(SYS_lstat, (long)name, (long)&info, 0) && S_ISLNK(info.st_mode);
#else
    return !lstat(name, &info) && S_ISLNK(info.st_mode);
#endif
#endif
}

int32_t bt_host_kind(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    DWORD attr = input ? GetFileAttributesW(input) : INVALID_FILE_ATTRIBUTES;
    bt_heap_free(input);
    if (attr == INVALID_FILE_ATTRIBUTES) return 0;
    return (attr & FILE_ATTRIBUTE_DIRECTORY) ? 2 : 1;
#else
    struct stat info;
#ifdef BT_NATIVE_FILES
    if (file_call(SYS_stat, (long)name, (long)&info, 0)) return 0;
#else
    if (stat(name, &info)) return 0;
#endif
    return S_ISDIR(info.st_mode) ? 2 : S_ISREG(info.st_mode);
#endif
}

struct entries { size_t count; char **names; };
void bt_host_release(struct entries *list) {
    for (size_t i = 0; i < list->count; ++i) bt_heap_free(list->names[i]);
    bt_heap_free(list->names);
    bt_heap_free(list);
}

static int append_name(struct entries *list, char *name) {
    if (!name) return 0;
    char **names = bt_heap_realloc(list->names, (list->count + 1) * sizeof(char *));
    if (!names) { bt_heap_free(name); return 0; }
    list->names = names;
    names[list->count++] = name;
    return 1;
}

static int compare_names(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

#ifdef BT_NATIVE_FILES
static int read_entries(long fd, struct entries *list) {
    // Linux x86-64 dirent fields match getdents64 record offsets.
    _Static_assert(offsetof(struct dirent, d_reclen) == 16, "unexpected record layout");
    _Static_assert(offsetof(struct dirent, d_name) == 19, "unexpected name offset");
    char buffer[8192];
    for (;;) {
        long n = file_call(SYS_getdents64, fd, (long)buffer, sizeof buffer);
        if (n <= 0) return n == 0;
        for (long offset = 0; offset < n;) {
            const char *record = buffer + offset;
            unsigned short length;
            memcpy(&length, record + offsetof(struct dirent, d_reclen), sizeof length);
            if (!append_name(list, bt_heap_strdup(record + offsetof(struct dirent, d_name)))) return 0;
            offset += length;
        }
    }
}
#endif

struct entries *bt_host_entries(const char *name) {
    struct entries *list = bt_heap_malloc(sizeof(*list));
    if (!list) return NULL;
    *list = (struct entries){0};
    int ok = 0;
#ifdef _WIN32
    wchar_t *dir = wide(name);
    if (dir) {
        size_t n = wcslen(dir);
        wchar_t *pattern = bt_heap_realloc(dir, (n + 3) * sizeof(wchar_t));
        if (!pattern) { bt_heap_free(dir); bt_heap_free(list); return NULL; }
        wcscpy(pattern + n, L"\\*");
        WIN32_FIND_DATAW entry;
        HANDLE handle = FindFirstFileW(pattern, &entry);
        bt_heap_free(pattern);
        if (handle != INVALID_HANDLE_VALUE) {
            do {
                ok = append_name(list, utf8(entry.cFileName));
            } while (ok && FindNextFileW(handle, &entry));
            ok = ok && GetLastError() == ERROR_NO_MORE_FILES;
            FindClose(handle);
        }
    }
#elif defined(BT_NATIVE_FILES)
    long fd = file_call(SYS_open, (long)name, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
    if (fd >= 0) {
        ok = read_entries(fd, list);
        if (file_call(SYS_close, fd, 0, 0)) ok = 0;
    }
#else
    DIR *dir = opendir(name);
    if (dir) {
        struct dirent *entry;
        ok = 1;
        while (ok && (entry = readdir(dir))) {
            ok = append_name(list, bt_heap_strdup(entry->d_name));
        }
        closedir(dir);
    }
#endif
    if (!ok) { bt_host_release(list); return NULL; }
    if (list->count > 1) qsort(list->names, list->count, sizeof(char *), compare_names);
    return list;
}

char *bt_host_entry(struct entries *list, uintptr_t index) {
    return index < list->count ? bt_heap_strdup(list->names[index]) : NULL;
}

// Capture argv while the platform startup code still owns it. The pointers
// remain valid for the lifetime of the process. Never free them in Parcel.
#if defined(__GLIBC__)
static int host_argc = -1;
static char **host_argv;
__attribute__((constructor))
static void capture_args(int argc, char **argv, char **envp) {
    (void)envp;
    host_argc = argc;
    host_argv = argv;
}
#elif defined(_MSC_VER)
#define host_argc __argc
#define host_argv __argv
#elif defined(__APPLE__)
#include <crt_externs.h>
#define host_argc (*_NSGetArgc())
#define host_argv (*_NSGetArgv())
#else
#define host_argc (-1)
#define host_argv ((char **)0)
#endif

int64_t bt_host_argc(void) { return host_argc; }
const char *bt_host_arg(int64_t index) {
    return index >= 0 && index < host_argc ? host_argv[index] : NULL;
}
