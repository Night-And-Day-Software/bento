declare class Box<T> {
    storage:HeapSlot
    declare pub new(value:T):Self {}
    declare pub get(self:ref Self):T {}
    declare pub borrow(self:ref Self):ref T {}
    declare pub borrow_mut(self:ref mut Self):ref mut T {}
    declare pub set(self:ref mut Self, value:T) {}
    declare pub into_inner(self:Self):T {}
}
declare class List<T> {
    storage:HeapSlot
    declare pub new():Self {}
    declare pub len(self:ref Self):int {}
    declare pub is_empty(self:ref Self):boolean { return self.len() == 0 }
    declare pub push(self:ref mut Self, value:T) {}
    declare pub get(self:ref Self, index:int):T {}
    declare pub borrow(self:ref Self, index:int):ref T {}
    declare pub borrow_mut(self:ref mut Self, index:int):ref mut T {}
    declare pub set(self:ref mut Self, index:int, value:T) {}
    declare pub clear(self:ref mut Self) {}
    declare take_last(self:ref mut Self):T {}
    declare pub pop(self:ref mut Self):Option<T> {
        if self.is_empty() { return none }
        return Some(self.take_last())
    }
}
