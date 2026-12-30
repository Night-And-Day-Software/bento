-- Keys and values share an index. Removal fills the gap with the last pair.
pub struct Map<K,V> {
    keys:List<K>
    values:List<V>
}
impl<K,V> Map<K,V> {
    declare pub new():Self {
        return Self { keys:List<K>.new(); values:List<V>.new() }
    }
    declare pub len(ref self):int { return self.keys.len() }
    declare pub is_empty(ref self):boolean { return self.keys.is_empty() }
    declare pub clear(ref mut self) {
        self.keys.clear()
        self.values.clear()
    }
    declare find(ref self, key:ref K):int {
        var i = 0
        while i < self.keys.len() {
            const candidate = self.keys.borrow(i)
            if candidate == key { return i }
            i += 1
        }
        return -1
    }
    declare pub contains_key(ref self, key:ref K):boolean {
        return self.find(ref key) >= 0
    }
    declare pub get(ref self, key:ref K):Option<V> {
        const i = self.find(ref key)
        if i < 0 { return None }
        return Some(self.values.get(i))
    }
    declare pub insert(ref mut self, key:K, value:V):boolean {
        const i = self.find(ref key)
        if i >= 0 {
            self.values.set(i, value)
            return false
        }
        self.keys.push(key)
        self.values.push(value)
        return true
    }
    declare pub remove(ref mut self, key:ref K):boolean {
        const i = self.find(ref key)
        if i < 0 { return false }
        match self.keys.pop() {
            case Some(k) { if i < self.keys.len() { self.keys.set(i, k) } }
            case None { panic("missing key") }
        }
        match self.values.pop() {
            case Some(v) { if i < self.values.len() { self.values.set(i, v) } }
            case None { panic("missing value") }
        }
        return true
    }
}

pub struct Set<T> { items:Map<T,boolean> }
impl<T> Set<T> {
    declare pub new():Self { return Self { items:Map<T,boolean>.new() } }
    declare pub len(ref self):int { return self.items.len() }
    declare pub is_empty(ref self):boolean { return self.items.is_empty() }
    declare pub clear(ref mut self) { self.items.clear() }
    declare pub contains(ref self, item:ref T):boolean { return self.items.contains_key(ref item) }
    declare pub insert(ref mut self, item:T):boolean { return self.items.insert(item, true) }
    declare pub remove(ref mut self, item:ref T):boolean { return self.items.remove(ref item) }
}
