@bake(std.json)
@bake(std.result)

declare test "constructed values" {
    var doc = json.object()
    doc.insert("answer", json.integer(42))
    assert_eq(doc.len(), 1)
}

declare test "nested values" {
    const source = " {{ \"items\": [true, false, null, -12.50e+3, \"hi\"] }} "
    const doc = result.unwrap_or(json.parse(ref source), json.null())
    assert_eq(json.stringify(ref doc), "{{\"items\":[true,false,null,-12.50e+3,\"hi\"]}}")
}

declare checked(source:string):json.Value {
    match json.parse(ref source) {
        case Ok(value) { return value }
        case Err(_) { panic("unexpected parse error") }
    }
}
declare reject(source:string) {
    const parsed = json.parse(ref source)
    if !result.is_err(ref parsed) { panic("accepted malformed JSON") }
}

declare test "object access and duplicate keys" {
    const doc = checked("{{\"k\":1,\"k\":2,\"other\":[]}}")
    assert_eq(doc.len(), 3)
    const key = "k"
    match doc.get(ref key) {
        case Some(value) { assert_eq(result.unwrap_or(value.as_int(), 0), 2) }
        case None { panic("missing key") }
    }
    match doc.key_at(2) {
        case Some(name) { assert_eq(result.unwrap_or(name.as_string(), ""), "other") }
        case None { panic("missing name") }
    }
    assert_eq(doc.stringify(), "{{\"k\":1,\"k\":2,\"other\":[]}}")
}

declare test "serialize built values" {
    var row = json.array()
    row.push(json.bool_value(false))
    row.push(json.null())
    const text = "a\n\"b\\"
    row.push(json.text(ref text))
    var root = json.object()
    root.insert("items", row)
    assert_eq(root.stringify(), "{{\"items\":[false,null,\"a\\u000a\\\"b\\\\\"]}}")
}

declare test "Unicode and escaped controls" {
    const doc = checked("\"\\u00e9\\u20ac\\uD83D\\uDE03\\/\\b\\f\\r\\n\\t\"")
    assert_eq(doc.stringify(), "\"é€😃/\\u0008\\u000c\\u000d\\u000a\\u0009\"")
    const nul = checked("\"a\\u0000b\"")
    assert_eq(nul.stringify(), "\"a\\u0000b\"")
    const bad = nul.as_string()
    assert(result.is_err(ref bad))
    const empty:List<u8> = []
    const raw = result.unwrap_or(nul.string_bytes(), empty)
    assert_eq(raw.len(), 3)
    assert(raw.get(1) == 0)
}

declare test "numbers keep precision" {
    const huge = checked("123456789012345678901234567890")
    assert_eq(result.unwrap_or(huge.number_text(), ""), "123456789012345678901234567890")
    const overflow = huge.as_int()
    assert(result.is_err(ref overflow))
    const minimum = checked("-9223372036854775808")
    assert_eq(result.unwrap_or(minimum.as_int(), 0), -9223372036854775807 - 1)
    const decimal = "-0.01E-10"
    const value = result.unwrap_or(json.number_value(ref decimal), json.null())
    assert_eq(value.stringify(), decimal)
}

declare test "invalid JSON" {
    reject("")
    reject("01")
    reject("1.")
    reject("1e+")
    reject("NaN")
    reject("true false")
    reject("[1,]")
    reject("{{\"key\" 1}}")
    reject("{{\"key\":[1,2,{{}}],}}")
    reject("\"bad\ntext\"")
    reject("\"\\q\"")
    reject("\"\\uD800\"")
    reject("\"\\udc00\"")
    reject("\"\\uD800\\u0041\"")
    reject("\"\\u0xx0\"")
    reject("\"open")
}

declare test "nesting bound and array access" {
    var source = "true"
    for i in 0..128 { source = "[{source}]" }
    const doc = checked(source.clone())
    assert_eq(doc.stringify(), source.clone())
    reject("[{source}]")
    const values = checked("[true]")
    match values.at(0) {
        case Some(flag) { assert(result.unwrap_or(flag.as_bool(), false)) }
        case None { panic("missing flag") }
    }
    match values.at(1) {
        case Some(_) { panic("unexpected value") }
        case None {}
    }
}
