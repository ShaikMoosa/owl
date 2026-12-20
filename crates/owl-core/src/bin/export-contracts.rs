use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let target = env::args()
        .nth(1)
        .unwrap_or_else(|| "contracts/actions.golden.json".to_string());
    let json = serde_json::to_string_pretty(&owl_core::actions::contract())
        .expect("action contract serializes");
    if let Some(parent) = Path::new(&target).parent() {
        fs::create_dir_all(parent).expect("contract directory can be created");
    }
    fs::write(&target, format!("{json}\n")).expect("contract snapshot is writable");
    println!("wrote {target}");
}
