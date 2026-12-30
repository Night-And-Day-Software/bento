@bake(std.bytes)
@bake(std.fs)
@bake(std.net)
@bake(std.result)
@bake(std.slice)

declare test "UTF-8 conversion" {
    const text = "hé"
    const data = bytes.from_utf8(ref text)
    assert_eq(data.len(), 3)
    assert_eq(result.unwrap_or(bytes.to_utf8(ref data), ""), text)
}

declare test "byte order and bounds" {
    var data:List<u8> = [0]
    bytes.push_u16_be(ref mut data, 258)
    bytes.push_u32_le(ref mut data, 16909060)
    const maximum:u64 = 18446744073709551615
    bytes.push_u64_be(ref mut data, maximum)
    const view = slice.view(ref data, 1, 7)
    assert(view.get(0) == 1)
    assert(view.get(2) == 4)
    assert_eq(result.unwrap_or(bytes.read_u16_le(ref data, 1), 0 as u16), 513 as u16)
    assert_eq(result.unwrap_or(bytes.read_u32_be(ref data, 3), 0 as u32), 67305985 as u32)
    assert_eq(result.unwrap_or(bytes.read_u64_le(ref data, 7), 0 as u64), maximum)
    const short = bytes.read_u64_be(ref data, 8)
    assert(result.is_err(ref short))
    const negative = bytes.read_u16_be(ref data, -1)
    assert(result.is_err(ref negative))
}

declare test "binary file and text validation" {
    const path = "keldro-test-binary-tmp.bin"
    assert(!fs.exists(ref path))
    var data:List<u8> = []
    assert_eq(result.unwrap_or(fs.write_bytes(ref path, ref data), -1), 0)
    while data.len() < 8200 { const byte = (data.len() % 256) as u8; data.push(byte) }
    assert_eq(result.unwrap_or(fs.append_bytes(ref path, ref data), -1), 8200)
    const empty:List<u8> = []
    const read = result.unwrap_or(fs.read_bytes(ref path), empty)
    const invalid = fs.read_to_string(ref path)
    assert(result.unwrap_or(fs.remove_file(ref path), false))
    assert(result.is_err(ref invalid))
    assert_eq(read.len(), 8200)
    var i = 0
    while i < read.len() {
        assert_eq(read.get(i), data.get(i))
        i += 1
    }
    const bad:List<u8> = [255]
    const rejected = bytes.to_utf8(ref bad)
    assert(result.is_err(ref rejected))
}

declare test "binary sockets" {
    const host = "127.0.0.1"
    const data:List<u8> = [0, 255, 1, 0]
    const server = net.TcpListener.bind(ref host, 0)
    const client = net.TcpStream.connect(ref host, server.local_port())
    const peer = server.accept()
    assert(client.write_bytes(ref data))
    const empty:List<u8> = []
    const got = result.unwrap_or(peer.read_exact_bytes(4), empty)
    assert_eq(got.len(), 4)
    assert(got.get(1) == 255)
    const socket = net.UdpSocket.bind(ref host, 0)
    assert(socket.send_bytes_to(ref host, socket.local_port(), ref data))
    const fallback:List<u8> = []
    const packet = result.unwrap_or(socket.recv_bytes(), fallback)
    assert_eq(packet.len(), 4)
    assert(packet.get(1) == 255)
    const zero:List<u8> = []
    assert(socket.send_bytes_to(ref host, socket.local_port(), ref zero))
    const received = socket.recv_bytes()
    assert(result.is_ok(ref received))
    assert(client.write_bytes(ref data))
    const invalid = peer.read_exact(4)
    assert(result.is_err(ref invalid))
}
