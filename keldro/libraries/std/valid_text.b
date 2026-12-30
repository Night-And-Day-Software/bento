-- Restrict the first continuation byte to exclude overlong encodings,
-- UTF-16 surrogates and code points above U+10FFFF.
declare valid_text(data:cstr, size:usize):boolean {
    var i:usize = 0
    unsafe {
        while i < size {
            const lead = *ptr_offset(data, i)
            i += 1
            if lead == 0 { return false }
            if lead >= 128 {
                if lead < 194 || lead > 244 { return false }
                var count:usize = 1
                if lead >= 224 { count = 2 }
                if lead >= 240 { count = 3 }
                if size - i < count { return false }
                const second = *ptr_offset(data, i)
                if lead == 224 && second < 160 { return false }
                if lead == 237 && second >= 160 { return false }
                if lead == 240 && second < 144 { return false }
                if lead == 244 && second >= 144 { return false }
                while count > 0 {
                    const byte = *ptr_offset(data, i)
                    if byte < 128 || byte > 191 { return false }
                    i += 1
                    count -= 1
                }
            }
        }
    }
    return true
}
