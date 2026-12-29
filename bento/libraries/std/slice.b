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
    pub declare set(ref mut self, index:int, value:T) {
        if index < 0 || index >= self.len() { panic("slice index out of bounds") }
        self.items.set(self.start + index, value)
    }
}
pub declare view_mut<@a,T>(items:ref mut @a List<T>, start:int, end:int):SliceMut<@a,T> {
    return SliceMut<T>.new(ref mut items, start, end)
}
