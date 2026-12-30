// Blocking sockets for std.net. The Bento owner holds the only live handle.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
typedef SOCKET bt_socket;
#define bt_close closesocket
static int bt_start(void) {
    static int ready;
    WSADATA data;
    if (!ready) ready = WSAStartup(MAKEWORD(2, 2), &data) == 0;
    return ready;
}
#else
#include <sys/socket.h>
#include <netdb.h>
#include <unistd.h>
#include <fcntl.h>
#include <arpa/inet.h>
typedef int bt_socket;
#define bt_close close
static int bt_start(void) { return 1; }
#endif

static struct addrinfo *bt_addresses(const char *host, int64_t port, int kind, int family) {
    if (!bt_start() || port < 0 || port > 65535 || !*host) return NULL;
    char service[6];
    snprintf(service, sizeof service, "%d", (int)port);
    struct addrinfo hints = {0}, *list = NULL;
    hints.ai_family = family;
    hints.ai_socktype = kind;
    return getaddrinfo(host, service, &hints, &list) == 0 ? list : NULL;
}

static int64_t bt_prepare(bt_socket fd) {
    if (fd == (bt_socket)-1) return -1;
    // Child processes must not keep a listener or connection alive.
#ifdef _WIN32
    if (!SetHandleInformation((HANDLE)fd, HANDLE_FLAG_INHERIT, 0)) {
#else
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) == -1) {
#endif
        bt_close(fd);
        return -1;
    }
#ifdef SO_NOSIGPIPE
    int on = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on)) {
        bt_close(fd);
        return -1;
    }
#endif
    return (int64_t)fd;
}

// 0 connects a TCP stream, 1 listens, 2 binds a datagram socket.
int64_t bt_net_open(const char *host, int64_t port, int32_t mode) {
    struct addrinfo *list = bt_addresses(host, port, mode == 2 ? SOCK_DGRAM : SOCK_STREAM, AF_UNSPEC);
    if (!list) return -1;
    int64_t handle = -1;
    for (struct addrinfo *a = list; a; a = a->ai_next) {
        bt_socket fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (fd == (bt_socket)-1) continue;
        int rc = mode ? bind(fd, a->ai_addr, a->ai_addrlen)
                      : connect(fd, a->ai_addr, a->ai_addrlen);
        if (!rc && mode == 1) rc = listen(fd, SOMAXCONN);
        if (!rc) {
            handle = bt_prepare(fd);
            break;
        }
        bt_close(fd);
    }
    freeaddrinfo(list);
    return handle;
}

void bt_net_close(int64_t fd) { if (fd != -1) bt_close((bt_socket)fd); }
int64_t bt_net_accept(int64_t fd) { return bt_prepare(accept((bt_socket)fd, NULL, NULL)); }

static int bt_local(bt_socket fd, struct sockaddr_storage *addr) {
    socklen_t size = sizeof *addr;
    return getsockname(fd, (struct sockaddr *)addr, &size);
}

int64_t bt_net_port(int64_t fd) {
    struct sockaddr_storage addr;
    if (bt_local((bt_socket)fd, &addr)) return -1;
    if (addr.ss_family == AF_INET6) return ntohs(((struct sockaddr_in6 *)&addr)->sin6_port);
    return ntohs(((struct sockaddr_in *)&addr)->sin_port);
}

int32_t bt_net_write(int64_t fd, const char *text) {
    size_t left = strlen(text);
    while (left) {
        int n = send((bt_socket)fd, text, left > 65536 ? 65536 : (int)left,
#ifdef MSG_NOSIGNAL
                     MSG_NOSIGNAL
#else
                     0
#endif
        );
        if (n <= 0) return -1;
        text += n;
        left -= n;
    }
    return 0;
}

int32_t bt_net_send_to(int64_t fd, const char *host, int64_t port, const char *text) {
    struct sockaddr_storage addr;
    size_t len = strlen(text);
    if (len > 65507 || bt_local((bt_socket)fd, &addr)) return -1;
    struct addrinfo *list = bt_addresses(host, port, SOCK_DGRAM, addr.ss_family);
    if (!list) return -1;
    int n = sendto((bt_socket)fd, text, (int)len, 0, list->ai_addr, list->ai_addrlen);
    freeaddrinfo(list);
    return n == (int)len ? 0 : -1;
}

char *bt_net_read(int64_t fd, int64_t size, int32_t udp) {
    if (fd == -1) return NULL;
    if (size < 0 || size > 16777216) return NULL;
    char *buf = malloc((size_t)size + 1);
    if (!buf) return NULL;
    int used = 0;
    while (used < size) {
        int n = recv((bt_socket)fd, buf + used, (int)size - used, 0);
        if (n < 0 || (!udp && !n) || memchr(buf + used, 0, n)) {
            free(buf);
            return NULL;
        }
        used += n;
        if (udp) break;
    }
    buf[used] = 0;
    return buf;
}

char *bt_net_resolve(const char *host) {
    struct addrinfo *list = bt_addresses(host, 0, SOCK_STREAM, AF_UNSPEC);
    if (!list) return NULL;
    char *text = malloc(NI_MAXHOST);
    if (text && getnameinfo(list->ai_addr, list->ai_addrlen, text, NI_MAXHOST,
                            NULL, 0, NI_NUMERICHOST)) {
        free(text);
        text = NULL;
    }
    freeaddrinfo(list);
    return text;
}
