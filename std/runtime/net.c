// Blocking sockets for std.net. The Parcel owner holds the only live handle.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

extern void *bt_heap_malloc(size_t);
extern void bt_heap_free(void *);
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
#include <sys/time.h>
#include <errno.h>
#include <poll.h>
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

int64_t bt_net_accept_timeout(int64_t fd, int64_t ms) {
    if (fd == -1 || ms < 0 || ms > INT32_MAX) return -1;
#ifdef _WIN32
    WSAPOLLFD item = {(SOCKET)fd, POLLRDNORM, 0};
    if (WSAPoll(&item, 1, (int)ms) != 1 || !(item.revents & POLLRDNORM)) return -1;
#else
    struct pollfd item = {(int)fd, POLLIN, 0};
    if (poll(&item, 1, (int)ms) != 1 || !(item.revents & POLLIN)) return -1;
#endif
    // A queued connection can disappear between readiness and accept.
    // Accept once without blocking, then restore normal listener semantics.
    bt_socket listener = (bt_socket)fd;
#ifdef _WIN32
    u_long on = 1, off = 0;
    if (ioctlsocket(listener, FIONBIO, &on)) return -1;
    bt_socket peer = accept(listener, NULL, NULL);
    int failed = ioctlsocket(listener, FIONBIO, &off);
    if (peer != INVALID_SOCKET && ioctlsocket(peer, FIONBIO, &off)) failed = 1;
#else
    int flags = fcntl(listener, F_GETFL);
    if (flags < 0 || fcntl(listener, F_SETFL, flags | O_NONBLOCK)) return -1;
    bt_socket peer = accept(listener, NULL, NULL);
    int failed = fcntl(listener, F_SETFL, flags);
    if (peer != -1 && fcntl(peer, F_SETFL, 0)) failed = 1;
#endif
    if (failed) {
        if (peer != (bt_socket)-1) bt_close(peer);
        return -1;
    }
    return bt_prepare(peer);
}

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

int32_t bt_net_timeout(int64_t fd, int64_t ms, int32_t writing) {
    if (fd == -1 || ms < 0 || ms > INT32_MAX) return -1;
#ifdef _WIN32
    DWORD timeout = (DWORD)ms;
#else
    struct timeval timeout = {ms / 1000, (ms % 1000) * 1000};
#endif
    return setsockopt((bt_socket)fd, SOL_SOCKET, writing ? SO_SNDTIMEO : SO_RCVTIMEO,
                      (const char *)&timeout, sizeof timeout);
}

// Inspect the error before any other socket or library call.
static int64_t bt_read_error(void) {
#ifdef _WIN32
    int code = WSAGetLastError();
    return code == WSAETIMEDOUT || code == WSAEWOULDBLOCK ? -2 : -1;
#else
    return errno == EAGAIN || errno == EWOULDBLOCK || errno == ETIMEDOUT ? -2 : -1;
#endif
}

int32_t bt_net_write(int64_t fd, const char *text, size_t left) {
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

int32_t bt_net_send_to(int64_t fd, const char *host, int64_t port, const char *text, size_t len) {
    struct sockaddr_storage addr;
    if (len > 65507 || bt_local((bt_socket)fd, &addr)) return -1;
    struct addrinfo *list = bt_addresses(host, port, SOCK_DGRAM, addr.ss_family);
    if (!list) return -1;
    int n = sendto((bt_socket)fd, text, (int)len, 0, list->ai_addr, list->ai_addrlen);
    freeaddrinfo(list);
    return n == (int)len ? 0 : -1;
}

int64_t bt_net_read(int64_t fd, char *buf, int64_t size, int32_t mode) {
    if (fd == -1 || size < 0 || size > 16777216) return -1;
    int used = 0;
    while (used < size) {
        int n = recv((bt_socket)fd, buf + used, (int)size - used, 0);
        if (n < 0) return bt_read_error();
        // 0 requires an exact TCP read, 1 receives a datagram, 2 reads once.
        if (mode != 0) return n;
        if (!n) return -1;
        used += n;
    }
    return used;
}

int64_t bt_net_recv_from(int64_t fd, char *data, char *host, int64_t *port) {
    struct sockaddr_storage peer;
    socklen_t len = sizeof peer;
    int n = recvfrom((bt_socket)fd, data, 65536, 0, (struct sockaddr *)&peer, &len);
    if (n < 0) return bt_read_error();
    if (getnameinfo((struct sockaddr *)&peer, len, host, 1025, NULL, 0, NI_NUMERICHOST))
        return -1;
    if (peer.ss_family == AF_INET6)
        *port = ntohs(((struct sockaddr_in6 *)&peer)->sin6_port);
    else
        *port = ntohs(((struct sockaddr_in *)&peer)->sin_port);
    return n;
}

char *bt_net_resolve(const char *host) {
    struct addrinfo *list = bt_addresses(host, 0, SOCK_STREAM, AF_UNSPEC);
    if (!list) return NULL;
    char *text = bt_heap_malloc(NI_MAXHOST);
    if (text && getnameinfo(list->ai_addr, list->ai_addrlen, text, NI_MAXHOST,
                            NULL, 0, NI_NUMERICHOST)) {
        bt_heap_free(text);
        text = NULL;
    }
    freeaddrinfo(list);
    return text;
}
