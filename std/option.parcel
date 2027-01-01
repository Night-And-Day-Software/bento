declare pub is_some<T>(item:ref Option<T>):boolean {
    match item { case Some(_) { return true }; case None { return false } }
}
declare pub is_none<T>(item:ref Option<T>):boolean { return !is_some(ref item) }
declare pub unwrap_or<T>(item:Option<T>,fallback:T):T {
    match item { case Some(value) { return value }; case None { return fallback } }
}
