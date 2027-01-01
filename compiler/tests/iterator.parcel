struct Counter { pub index:int }
impl Counter {
    pub declare next(ref mut self):Option<int> {
        if self.index == 4 { return none }
        self.index += 1
        return Some(self.index)
    }
}
declare test "iterator resumes after break" {
    var cursor = Counter { index:0 }
    var total = 0
    for item in cursor {
        if item == 1 { continue }
        total += item
        break
    }
    for item in cursor { total += item }
    assert_eq(total, 9)
}
