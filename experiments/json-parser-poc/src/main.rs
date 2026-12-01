use json_syntax::{Parse, Value};

fn main() {
    let source = r#"{"n":-0,"x":1E+00}"#;
    let (value, code_map) = Value::parse_str(source).expect("valid JSON");
    println!("value={value:?} fragments={code_map:?}");
}
