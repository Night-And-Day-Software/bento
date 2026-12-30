extern "C" {
    declare bt_net_resolve(host:cstr):ptr<mut u8>
    declare bt_net_open(host:cstr, port:int, mode:i32):int
    declare bt_net_close(fd:int)
    declare bt_net_port(fd:int):int
    declare bt_net_accept(fd:int):int
    declare bt_net_accept_timeout(fd:int, ms:int):int
    declare bt_net_write(fd:int, text:cstr, length:usize):i32
    declare bt_net_send_to(fd:int, host:cstr, port:int, text:cstr, length:usize):i32
    declare bt_net_read(fd:int, data:ptr<mut u8>, size:int, mode:i32):int
    declare bt_net_timeout(fd:int, ms:int, writing:i32):i32
    declare bt_net_recv_from(fd:int, data:ptr<mut u8>, host:ptr<mut u8>, port:ptr<mut int>):int
    declare malloc(size:usize):ptr<mut u8>
    declare strlen(data:cstr):usize
    declare free(data:ptr<mut u8>)
}

declare read_error(code:int):string {
    if code == -2 { return "socket read timed out" }
    return "socket read failed"
}

declare receive(fd:int, size:int, mode:i32):Result<string, string> {
    unsafe {
        if size < 0 || size > 16777216 { return Err("invalid read size") }
        const data = malloc(size as usize + 1)
        if data as usize == 0 { return Err("allocation failed") }
        const count = bt_net_read(fd, data, size, mode)
        if count < 0 { free(data); return Err(read_error(count)) }
        if !valid_text(data as cstr, count as usize) {
            free(data)
            return Err("expected UTF-8 text")
        }
        *ptr_offset(data, count as usize) = 0
        return Ok(take_utf8(data))
    }
}

declare receive_bytes(fd:int, size:int, mode:i32):Result<List<u8>, string> {
    unsafe {
        if size < 0 || size > 16777216 { return Err("invalid read size") }
        const data = malloc(size as usize + 1)
        if data as usize == 0 { return Err("allocation failed") }
        const count = bt_net_read(fd, data, size, mode)
        if count < 0 { free(data); return Err(read_error(count)) }
        const items = copy_in(data as cstr, count as usize)
        free(data)
        return Ok(items)
    }
}

declare pub class TcpStream {
    fd:int
    declare pub connect(host:ref string, port:int):Self {
        unsafe { return Self { fd:bt_net_open(string_data(ref host), port, 0) } }
    }
    declare pub from_listener_timeout(listener:ref TcpListener, ms:int):Self {
        unsafe { return Self { fd:bt_net_accept_timeout(listener.as_raw_socket(), ms) } }
    }
    declare pub from_listener(listener:ref TcpListener):Self {
        unsafe { return Self { fd:bt_net_accept(listener.as_raw_socket()) } }
    }
    declare pub is_open(ref self):boolean { return self.fd != -1 }
    declare pub local_port(ref self):int { unsafe { return bt_net_port(self.fd) } }
    declare pub set_read_timeout(ref self, ms:int):boolean {
        unsafe { return bt_net_timeout(self.fd, ms, 0) == 0 }
    }
    declare pub set_write_timeout(ref self, ms:int):boolean {
        unsafe { return bt_net_timeout(self.fd, ms, 1) == 0 }
    }
    declare pub write_all(ref self, text:ref string):boolean {
        unsafe { return self.is_open() && bt_net_write(self.fd, string_data(ref text), byte_count(ref text) as usize) == 0 }
    }
    declare pub write_bytes(ref self, items:ref List<u8>):boolean {
        unsafe {
            if !self.is_open() { return false }
            const data = copy_out(ref items)
            if data as usize == 0 { return false }
            const status = bt_net_write(self.fd, data as cstr, items.len() as usize)
            free(data)
            return status == 0
        }
    }
    declare pub read_bytes(ref self, limit:int):Result<List<u8>,string> {
        if limit <= 0 { return Err("invalid read size") }
        return receive_bytes(self.fd, limit, 2)
    }
    declare pub read_exact_bytes(ref self, size:int):Result<List<u8>,string> {
        return receive_bytes(self.fd, size, 0)
    }
    declare pub read_exact(ref self, size:int):Result<string, string> {
        return receive(self.fd, size, 0)
    }
    declare drop(ref mut self) { unsafe { bt_net_close(self.fd) } }
}

declare pub class TcpListener {
    fd:int
    declare pub bind(host:ref string, port:int):Self {
        unsafe { return Self { fd:bt_net_open(string_data(ref host), port, 1) } }
    }
    declare pub is_open(ref self):boolean { return self.fd != -1 }
    declare pub local_port(ref self):int { unsafe { return bt_net_port(self.fd) } }
    declare pub as_raw_socket(ref self):int { return self.fd }
    declare pub accept_timeout(ref self, ms:int):TcpStream {
        return TcpStream.from_listener_timeout(ref self, ms)
    }
    declare pub accept(ref self):TcpStream { return TcpStream.from_listener(ref self) }
    declare drop(ref mut self) { unsafe { bt_net_close(self.fd) } }
}

pub struct Datagram {
    pub host:string
    pub port:int
    pub data:List<u8>
}

declare pub class UdpSocket {
    fd:int
    declare pub bind(host:ref string, port:int):Self {
        unsafe { return Self { fd:bt_net_open(string_data(ref host), port, 2) } }
    }
    declare pub is_open(ref self):boolean { return self.fd != -1 }
    declare pub local_port(ref self):int { unsafe { return bt_net_port(self.fd) } }
    declare pub set_read_timeout(ref self, ms:int):boolean {
        unsafe { return bt_net_timeout(self.fd, ms, 0) == 0 }
    }
    declare pub set_write_timeout(ref self, ms:int):boolean {
        unsafe { return bt_net_timeout(self.fd, ms, 1) == 0 }
    }
    declare pub send_to(ref self, host:ref string, port:int, text:ref string):boolean {
        unsafe { return bt_net_send_to(self.fd, string_data(ref host), port, string_data(ref text), byte_count(ref text) as usize) == 0 }
    }
    declare pub send_bytes_to(ref self, host:ref string, port:int, items:ref List<u8>):boolean {
        unsafe {
            if !self.is_open() { return false }
            const data = copy_out(ref items)
            if data as usize == 0 { return false }
            const status = bt_net_send_to(self.fd, string_data(ref host), port, data as cstr, items.len() as usize)
            free(data)
            return status == 0
        }
    }
    declare pub recv_from(ref self):Result<Datagram,string> {
        unsafe {
            const data = malloc(65536)
            if data as usize == 0 { return Err("allocation failed") }
            const host = malloc(1025)
            if host as usize == 0 { free(data); return Err("allocation failed") }
            const storage = malloc(8)
            if storage as usize == 0 { free(host); free(data); return Err("allocation failed") }
            const port = storage as ptr<mut int>
            const count = bt_net_recv_from(self.fd, data, host, port)
            if count < 0 {
                free(storage)
                free(host)
                free(data)
                return Err(read_error(count))
            }
            const number = *port
            free(storage)
            const items = copy_in(data as cstr, count as usize)
            free(data)
            if !valid_text(host as cstr, strlen(host as cstr)) {
                free(host)
                return Err("invalid address text")
            }
            return Ok(Datagram { host:take_utf8(host); port:number; data:items })
        }
    }
    declare pub recv_bytes(ref self):Result<List<u8>,string> {
        return receive_bytes(self.fd, 65536, 1)
    }
    declare pub recv(ref self):Result<string, string> { return receive(self.fd, 65536, 1) }
    declare drop(ref mut self) { unsafe { bt_net_close(self.fd) } }
}

--- Return the first numeric address from the system resolver.
declare pub resolve(host:ref string):Result<string, string> {
    unsafe {
        const data = bt_net_resolve(string_data(ref host))
        if data as usize == 0 { return Err("address resolution failed") }
        const view = data as cstr
        if !valid_text(view, strlen(view)) {
            free(data)
            return Err("invalid address text")
        }
        return Ok(take_utf8(data))
    }
}
