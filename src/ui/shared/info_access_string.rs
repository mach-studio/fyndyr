pub fn info_access_string(bits: u32) -> String {
    let read = bits & 0b100 != 0;
    let write = bits & 0b010 != 0;
    let exec = bits & 0b001 != 0;

    match (read, write, exec) {
        (true, true, _) => "Read & Write".to_string(),
        (true, false, _) => "Read only".to_string(),
        (false, true, _) => "Write only".to_string(),
        (false, false, true) => "Execute".to_string(),
        _ => "No access".to_string(),
    }
}
