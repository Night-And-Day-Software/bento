@bake(std.slice.{Iter, IterMut})

pub struct Entry<K,V> { pub key:K; pub value:V }
pub struct Entries<@a,K,V> {
    items:ref @a Map<K,V>
    position:int
}
impl<@a,K,V> Entries<@a,K,V> {
    declare pub new<@b>(items:ref @b Map<K,V>):Entries<@b,K,V> { return Self { items:ref items; position:0 } }
    declare pub next(ref mut self):Option<Entry<K,V>> {
        if self.position == self.items.len() { return None }
        const i = self.position
        self.position += 1
        return Some(self.items.entry_at(i))
    }
}

-- Keys and values share an index. Removal fills the gap with the last pair.
pub struct Map<K,V> {
    keys:List<K>
    values:List<V>
    heads:List<int>
    links:List<int>
}
impl<K,V> Map<K,V> {
    declare pub new():Self {
        return Self { keys:List<K>.new(); values:List<V>.new(); heads:List<int>.new(); links:List<int>.new() }
    }
    declare pub len(ref self):int { return self.keys.len() }
    declare pub is_empty(ref self):boolean { return self.keys.is_empty() }
    declare pub clear(ref mut self) {
        self.keys.clear()
        self.values.clear()
        self.heads.clear()
        self.links.clear()
    }
    declare pub keys(ref self):Iter<K> {
        return Iter<K>.new(ref self.keys, 0, self.keys.len())
    }
    declare pub values(ref self):Iter<V> {
        return Iter<V>.new(ref self.values, 0, self.values.len())
    }
    declare pub values_mut(ref mut self):IterMut<V> {
        const end = self.values.len()
        return IterMut<V>.new(ref mut self.values, 0, end)
    }
    declare pub entry_at(ref self, i:int):Entry<K,V> { return Entry<K,V> { key:self.keys.get(i); value:self.values.get(i) } }
    declare pub entries(ref self):Entries<K,V> {
        return Entries<K,V>.new(ref self)
    }
    -- Each bucket holds the first dense index in a chain, or -1.
    declare bucket(ref self, i:int):int {
        const k = self.keys.borrow(i)
        return key_hash(ref k) % self.heads.len()
    }
    declare link(ref mut self, i:int) {
        const b = self.bucket(i)
        const head = self.heads.get(b)
        self.links.set(i, head)
        self.heads.set(b, i)
    }
    declare unlink(ref mut self, i:int) {
        const b = self.bucket(i)
        var node = self.heads.get(b)
        const next = self.links.get(i)
        if node == i { self.heads.set(b, next); return }
        while self.links.get(node) != i { node = self.links.get(node) }
        self.links.set(node, next)
    }
    declare grow(ref mut self) {
        var size = self.heads.len() * 2
        if size == 0 { size = 8 }
        self.heads.clear()
        for i in 0..size { self.heads.push(-1) }
        const count = self.keys.len()
        for j in 0..count { self.link(j) }
    }
    declare find(ref self, key:ref K):int {
        if self.heads.is_empty() { return -1 }
        var i = self.heads.get(key_hash(ref key) % self.heads.len())
        while i >= 0 {
            const candidate = self.keys.borrow(i)
            if candidate == key { return i }
            i = self.links.get(i)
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
        const index = self.keys.len()
        if index >= self.heads.len() { self.grow() }
        self.keys.push(key)
        self.values.push(value)
        self.links.push(-1)
        self.link(index)
        return true
    }
    declare pub remove(ref mut self, key:ref K):boolean {
        const i = self.find(ref key)
        if i < 0 { return false }
        const last = self.keys.len() - 1
        self.unlink(i)
        if last != i { self.unlink(last) }
        self.links.pop()
        match self.keys.pop() {
            case Some(k) { if i < self.keys.len() { self.keys.set(i, k) } }
            case None { panic("missing key") }
        }
        match self.values.pop() {
            case Some(v) { if i < self.values.len() { self.values.set(i, v) } }
            case None { panic("missing value") }
        }
        if last != i { self.link(i) }
        return true
    }
}

pub struct Set<T> { items:Map<T,boolean> }
impl<T> Set<T> {
    declare pub new():Self { return Self { items:Map<T,boolean>.new() } }
    declare pub len(ref self):int { return self.items.len() }
    declare pub is_empty(ref self):boolean { return self.items.is_empty() }
    declare pub clear(ref mut self) { self.items.clear() }
    declare pub iter(ref self):Iter<T> { return self.items.keys() }
    declare pub contains(ref self, item:ref T):boolean { return self.items.contains_key(ref item) }
    declare pub insert(ref mut self, item:T):boolean { return self.items.insert(item, true) }
    declare pub remove(ref mut self, item:ref T):boolean { return self.items.remove(ref item) }
}
