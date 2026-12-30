@bake(std.net)
@bake(std.result)

declare test "TCP round trip" {
    const host = "127.0.0.1"
    const server = net.TcpListener.bind(ref host, 0)
    assert(server.is_open())
    const client = net.TcpStream.connect(ref host, server.local_port())
    assert(client.is_open())
    const peer = server.accept()
    assert(peer.is_open())
    const msg = "hé"
    assert(client.write_all(ref msg))
    assert_eq(result.unwrap_or(peer.read_exact(3), ""), "hé")
    assert(peer.write_all(ref msg))
    assert_eq(result.unwrap_or(client.read_exact(3), ""), "hé")
}
declare test "UDP datagram" {
    const host = "127.0.0.1"
    const socket = net.UdpSocket.bind(ref host, 0)
    assert(socket.is_open())
    const msg = "ping"
    assert(socket.send_to(ref host, socket.local_port(), ref msg))
    assert_eq(result.unwrap_or(socket.recv(), ""), "ping")
}
declare test "invalid port" {
    const host = "localhost"
    const client = net.TcpStream.connect(ref host, 65536)
    assert(!client.is_open())
}
declare test "system resolver" {
    const host = "127.0.0.1"
    assert_eq(result.unwrap_or(net.resolve(ref host), ""), "127.0.0.1")
    const local = "localhost"
    const addr = net.resolve(ref local)
    assert(result.is_ok(ref addr))
    const empty = ""
    const bad = net.resolve(ref empty)
    assert(result.is_err(ref bad))
}
declare test "TCP short reads and UTF-8 boundaries" {
    const host = "127.0.0.1"
    const server = net.TcpListener.bind(ref host, 0)
    assert(server.is_open())
    const client = net.TcpStream.connect(ref host, server.local_port())
    assert(client.is_open())
    {
        const peer = server.accept()
        const text = "é"
        assert(peer.write_all(ref text))
    }
    const invalid = client.read_exact(1)
    assert(result.is_err(ref invalid))
    const short = client.read_exact(2)
    assert(result.is_err(ref short))
    const too_large = client.read_exact(16777217)
    assert(result.is_err(ref too_large))
}
