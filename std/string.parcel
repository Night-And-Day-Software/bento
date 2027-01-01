declare pub is_empty(text:ref string):boolean { return text == "" }
declare pub equals(a:ref string,b:ref string):boolean { return a == b }
declare pub copy(text:ref string):string { return text.clone() }
declare pub or_default(text:string,fallback:string):string {
    if is_empty(ref text) { return fallback }
    return text
}
declare pub len(text:ref string):int { return byte_count(ref text) }
declare pub concat(a:ref string,b:ref string):string { return join_strings(ref a,ref b) }
