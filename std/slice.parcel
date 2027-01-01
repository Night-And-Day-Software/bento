pub struct Slice<@a,T> {
    items:ref @a List<T>
    start:int
    end:int
}
impl<@a,T> Slice<@a,T> {
    pub declare new<@b>(items:ref @b List<T>, start:int, end:int):Slice<@b,T> {
        if start < 0 || end < start || end > items.len() { panic("invalid slice bounds") }
        return Self { items:ref items; start:start; end:end }
    }
    pub declare len(ref self):int { return self.end - self.start }
    pub declare iter(ref self):Iter<T> {
        return Iter<T>.new(ref self.items, self.start, self.end)
    }
    pub declare get(ref self, index:int):T {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        return self.items.get(self.start + index)
    }
}

pub declare view<@a,T>(items:ref @a List<T>, start:int, end:int):Slice<@a,T> {
    return Slice<T>.new(ref items, start, end)
}

pub struct Iter<@a,T> {
    items:ref @a List<T>
    position:int
    end:int
}
impl<@a,T> Iter<@a,T> {
    pub declare new<@b>(items:ref @b List<T>, start:int, end:int):Iter<@b,T> {
        if start < 0 || end < start || end > items.len() { panic("invalid slice bounds") }
        return Self { items:ref items; position:start; end:end }
    }
    pub declare next(ref mut self):Option<T> {
        if self.position == self.end { return none }
        const item = self.items.get(self.position)
        self.position += 1
        return Some(item)
    }
}
pub declare iter<@a,T>(items:ref @a List<T>):Iter<@a,T> {
    return Iter<T>.new(ref items, 0, items.len())
}

pub struct SliceMut<@a,T> {
    items:ref mut @a List<T>
    start:int
    end:int
}
impl<@a,T> SliceMut<@a,T> {
    pub declare new<@b>(items:ref mut @b List<T>, start:int, end:int):SliceMut<@b,T> {
        if start < 0 || end < start || end > items.len() { panic("invalid slice bounds") }
        return Self { items:ref mut items; start:start; end:end }
    }
    pub declare len(ref self):int { return self.end - self.start }
    pub declare get(ref self, index:int):T {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        return self.items.get(self.start + index)
    }
    pub declare iter_mut(ref mut self):IterMut<T> {
        return IterMut<T>.new(ref mut self.items, self.start, self.end)
    }
    pub declare set(ref mut self, index:int, value:T) {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        self.items.set(self.start + index, value)
    }
}
pub declare view_mut<@a,T>(items:ref mut @a List<T>, start:int, end:int):SliceMut<@a,T> {
    return SliceMut<T>.new(ref mut items, start, end)
}

struct ArraySlice<@a,A,T> {
    items:ref @a A
    start:int
    end:int
}
impl<@a,A,T> ArraySlice<@a,A,T> {
    pub declare new<@b>(items:ref @b A, start:int, end:int):ArraySlice<@b,A,T> {
        if start < 0 || end < start || end > array_len(items) { panic("invalid slice bounds") }
        return Self { items:ref items; start:start; end:end }
    }
    pub declare len(ref self):int { return self.end - self.start }
    pub declare get(ref self, index:int):T {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        return self.items[self.start + index].clone()
    }
    pub declare iter(ref self):ArrayIter<A,T> {
        return ArrayIter<A,T>.new(ref self.items, self.start, self.end)
    }
}
declare array_view<@a,A,T>(items:ref @a A, start:int, end:int):ArraySlice<@a,A,T> {
    return ArraySlice<A,T>.new(ref items, start, end)
}

struct ArrayIter<@a,A,T> {
    items:ref @a A
    position:int
    end:int
}
impl<@a,A,T> ArrayIter<@a,A,T> {
    pub declare new<@b>(items:ref @b A, start:int, end:int):ArrayIter<@b,A,T> {
        return Self { items:ref items; position:start; end:end }
    }
    pub declare next(ref mut self):Option<T> {
        if self.position == self.end { return none }
        const item = self.items[self.position].clone()
        self.position += 1
        return Some(item)
    }
}
declare array_iter<@a,A,T>(items:ref @a A):ArrayIter<@a,A,T> {
    return ArrayIter<A,T>.new(ref items, 0, array_len(items))
}

struct ArraySliceMut<@a,A,T> {
    items:ref mut @a A
    start:int
    end:int
}
impl<@a,A,T> ArraySliceMut<@a,A,T> {
    pub declare new<@b>(items:ref mut @b A, start:int, end:int):ArraySliceMut<@b,A,T> {
        if start < 0 || end < start || end > array_len(items) { panic("invalid slice bounds") }
        return Self { items:ref mut items; start:start; end:end }
    }
    pub declare len(ref self):int { return self.end - self.start }
    pub declare get(ref self, index:int):T {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        return self.items[self.start + index].clone()
    }
    pub declare iter_mut(ref mut self):ArrayIterMut<A,T> {
        return ArrayIterMut<A,T>.new(ref mut self.items, self.start, self.end)
    }
    pub declare set(ref mut self, index:int, value:T) {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        self.items[self.start + index] = value
    }
}
declare array_view_mut<@a,A,T>(items:ref mut @a A, start:int, end:int):ArraySliceMut<@a,A,T> {
    return ArraySliceMut<A,T>.new(ref mut items, start, end)
}

pub struct IterMut<@a,T> {
    items:ref mut @a List<T>
    position:int
    end:int
    active:boolean
}
impl<@a,T> IterMut<@a,T> {
    pub declare new<@b>(items:ref mut @b List<T>, start:int, end:int):IterMut<@b,T> {
        if start < 0 || end < start || end > items.len() { panic("invalid slice bounds") }
        return Self { items:ref mut items; position:start; end:end; active:false }
    }
    pub declare advance(ref mut self):boolean {
        if self.active && self.position < self.end { self.position += 1 }
        self.active = true
        return self.position < self.end
    }
    pub declare current(ref mut self):ref mut T {
        if !self.active || self.position >= self.end { panic("no current element") }
        return ref mut self.items[self.position]
    }
}
pub declare iter_mut<@a,T>(items:ref mut @a List<T>):IterMut<@a,T> {
    const end = items.len()
    return IterMut<T>.new(ref mut items, 0, end)
}

struct ArrayIterMut<@a,A,T> {
    items:ref mut @a A
    position:int
    end:int
    active:boolean
}
impl<@a,A,T> ArrayIterMut<@a,A,T> {
    pub declare new<@b>(items:ref mut @b A, start:int, end:int):ArrayIterMut<@b,A,T> {
        if start < 0 || end < start || end > array_len(items) { panic("invalid slice bounds") }
        return Self { items:ref mut items; position:start; end:end; active:false }
    }
    pub declare advance(ref mut self):boolean {
        if self.active && self.position < self.end { self.position += 1 }
        self.active = true
        return self.position < self.end
    }
    pub declare current(ref mut self):ref mut T {
        if !self.active || self.position >= self.end { panic("no current element") }
        return ref mut self.items[self.position]
    }
}
declare array_iter_mut<@a,A,T>(items:ref mut @a A):ArrayIterMut<@a,A,T> {
    const end = array_len(items)
    return ArrayIterMut<A,T>.new(ref mut items, 0, end)
}
