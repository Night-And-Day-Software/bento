declare pub is_ok<T,E>(item:ref Result<T,E>):boolean {
    match item { case Ok(_) { return true }; case Err(_) { return false } }
}
declare pub is_err<T,E>(item:ref Result<T,E>):boolean { return !is_ok(ref item) }
declare pub unwrap_or<T,E>(item:Result<T,E>,fallback:T):T {
    match item { case Ok(value) { return value }; case Err(_) { return fallback } }
}
