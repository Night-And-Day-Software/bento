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

declare test "partial TCP reads and EOF" {
    const host = "127.0.0.1"
    const server = net.TcpListener.bind(ref host, 0)
    const client = net.TcpStream.connect(ref host, server.local_port())
    assert(client.set_read_timeout(2000))
    assert(client.set_write_timeout(2000))
    assert(!client.set_read_timeout(-1))
    const invalid = client.read_bytes(0)
    assert(result.is_err(ref invalid))
    {
        const peer = server.accept()
        const message:List<u8> = [255]
        assert(peer.write_bytes(ref message))
        const empty:List<u8> = []
        const chunk = result.unwrap_or(client.read_bytes(64), empty)
        assert_eq(chunk.len(), 1)
        assert(chunk.get(0) == 255)
    }
    const fallback:List<u8> = [1]
    const eof = result.unwrap_or(client.read_bytes(64), fallback)
    assert_eq(eof.len(), 0)
}

declare test "UDP timeout and sender reply" {
    const host = "127.0.0.1"
    const server = net.UdpSocket.bind(ref host, 0)
    const client = net.UdpSocket.bind(ref host, 0)
    assert(server.set_read_timeout(30))
    assert(server.set_write_timeout(1000))
    assert(!client.set_write_timeout(2147483648))
    match server.recv_from() {
        case Err(reason) { assert_eq(reason, "socket read timed out") }
        case Ok(_) { panic("unexpected datagram") }
    }
    assert(server.set_read_timeout(0))
    assert(server.set_read_timeout(2000))
    assert(client.set_read_timeout(2000))
    const data:List<u8> = [0, 255]
    assert(client.send_bytes_to(ref host, server.local_port(), ref data))
    match server.recv_from() {
        case Ok(packet) {
            assert_eq(packet.port, client.local_port())
            assert_eq(packet.data.len(), 2)
            assert(packet.data.get(1) == 255)
            const reply = "ok"
            assert(server.send_to(ref packet.host, packet.port, ref reply))
            assert_eq(packet.host, host)
        }
        case Err(_) { panic("missing datagram") }
    }
    assert_eq(result.unwrap_or(client.recv(), ""), "ok")
}

declare test "listener readiness and TCP timeout" {
    const host = "127.0.0.1"
    const server = net.TcpListener.bind(ref host, 0)
    const pending = server.accept_timeout(0)
    assert(!pending.is_open())
    const client = net.TcpStream.connect(ref host, server.local_port())
    assert(client.is_open())
    const peer = server.accept_timeout(2000)
    assert(peer.is_open())
    assert(peer.set_read_timeout(30))
    match peer.read_bytes(1) {
        case Err(reason) { assert_eq(reason, "socket read timed out") }
        case Ok(_) { panic("unexpected TCP data") }
    }
}
