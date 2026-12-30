-- Internal copies never expose pointers into movable List storage.
declare copy_out(items:ref List<u8>):ptr<mut u8> {
    unsafe {
        const data = malloc(items.len() as usize + 1)
        if data as usize != 0 {
            var i = 0
            while i < items.len() {
                *ptr_offset(data, i as usize) = items.get(i)
                i += 1
            }
            *ptr_offset(data, i as usize) = 0
        }
        return data
    }
}

declare copy_in(data:cstr, size:usize):List<u8> {
    var items:List<u8> = []
    var i:usize = 0
    unsafe {
        while i < size {
            items.push(*ptr_offset(data, i))
            i += 1
        }
    }
    return items
}
