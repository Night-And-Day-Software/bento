
// Native ABI boundary for std.time and std.process.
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

int64_t bt_host_run(const char *path, const char **argv) {
    wchar_t *program = wide(path), *line = command_line(argv);
    STARTUPINFOW start = { .cb = sizeof(start) };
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
#else
#include <errno.h>
#include <time.h>
#include <unistd.h>
#include <sys/wait.h>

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

int64_t bt_host_run(const char *path, char **argv) {
    pid_t pid = fork();
    if (!pid) {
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

FILE *bt_host_open(const char *name, const char *mode) {
    wchar_t *path = wide(name), *flags = wide(mode);
    FILE *file = path && flags ? _wfopen(path, flags) : NULL;
    free(path);
    free(flags);
    return file;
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
char *bt_host_env(const char *name) {
    const char *value = getenv(name);
    return value ? strdup(value) : NULL;
}
char *bt_host_cwd(void) { return getcwd(NULL, 0); }
FILE *bt_host_open(const char *name, const char *mode) { return fopen(name, mode); }
int32_t bt_host_move(const char *from, const char *to) { return rename(from, to); }
int32_t bt_host_access(const char *name) { return access(name, F_OK); }
int32_t bt_host_unlink(const char *name) { return unlink(name); }
int32_t bt_host_mkdir(const char *name) { return mkdir(name, 0777); }
int32_t bt_host_rmdir(const char *name) { return rmdir(name); }
int32_t bt_host_windows(void) { return 0; }
#endif

char *bt_host_part(const char *data, uintptr_t size) {
    if (size == UINTPTR_MAX) return NULL;
    char *out = malloc(size + 1);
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
#include <sys/stat.h>
#endif
char *bt_host_canonical(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    wchar_t *full = input ? _wfullpath(NULL, input, 0) : NULL;
    char *out = utf8(full);
    free(input);
    free(full);
    return out;
#else
    return realpath(name, NULL);
#endif
}

int32_t bt_host_link(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    DWORD attr = input ? GetFileAttributesW(input) : INVALID_FILE_ATTRIBUTES;
    free(input);
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
#else
    struct stat info;
    return !lstat(name, &info) && S_ISLNK(info.st_mode);
#endif
}

int32_t bt_host_kind(const char *name) {
#ifdef _WIN32
    wchar_t *input = wide(name);
    DWORD attr = input ? GetFileAttributesW(input) : INVALID_FILE_ATTRIBUTES;
    free(input);
    if (attr == INVALID_FILE_ATTRIBUTES) return 0;
    return (attr & FILE_ATTRIBUTE_DIRECTORY) ? 2 : 1;
#else
    struct stat info;
    if (stat(name, &info)) return 0;
    return S_ISDIR(info.st_mode) ? 2 : S_ISREG(info.st_mode);
#endif
}

struct entries { size_t count; char **names; };
void bt_host_release(struct entries *list) {
    for (size_t i = 0; i < list->count; ++i) free(list->names[i]);
    free(list->names);
    free(list);
}

static int append_name(struct entries *list, char *name) {
    if (!name) return 0;
    char **names = realloc(list->names, (list->count + 1) * sizeof(char *));
    if (!names) { free(name); return 0; }
    list->names = names;
    names[list->count++] = name;
    return 1;
}

static int compare_names(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

struct entries *bt_host_entries(const char *name) {
    struct entries *list = calloc(1, sizeof(*list));
    if (!list) return NULL;
    int ok = 0;
#ifdef _WIN32
    wchar_t *dir = wide(name);
    if (dir) {
        size_t n = wcslen(dir);
        wchar_t *pattern = realloc(dir, (n + 3) * sizeof(wchar_t));
        if (!pattern) { free(dir); free(list); return NULL; }
        wcscpy(pattern + n, L"\\*");
        WIN32_FIND_DATAW entry;
        HANDLE handle = FindFirstFileW(pattern, &entry);
        free(pattern);
        if (handle != INVALID_HANDLE_VALUE) {
            do {
                ok = append_name(list, utf8(entry.cFileName));
            } while (ok && FindNextFileW(handle, &entry));
            ok = ok && GetLastError() == ERROR_NO_MORE_FILES;
            FindClose(handle);
        }
    }
#else
    DIR *dir = opendir(name);
    if (dir) {
        struct dirent *entry;
        ok = 1;
        while (ok && (entry = readdir(dir))) {
            ok = append_name(list, strdup(entry->d_name));
        }
        closedir(dir);
    }
#endif
    if (!ok) { bt_host_release(list); return NULL; }
    if (list->count > 1) qsort(list->names, list->count, sizeof(char *), compare_names);
    return list;
}

char *bt_host_entry(struct entries *list, uintptr_t index) {
    return index < list->count ? strdup(list->names[index]) : NULL;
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
