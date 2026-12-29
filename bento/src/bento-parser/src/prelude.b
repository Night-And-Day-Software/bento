declare enum Option<T> {
    Some(value:T)
    None
}
declare enum Result<T,E> {
    Ok(value:T)
    Err(error:E)
}
