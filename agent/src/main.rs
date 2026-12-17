//! Tabi · agente (rig) + API Axum (F5).

mod content;

fn main() {
    println!("tabi-agent: scaffold (F0)");
    for rel in ["prompts/system.md", "evals/evals.jsonl"] {
        match content::resolve(rel) {
            Some(path) => println!("  {rel}: {}", path.display()),
            None => println!("  {rel}: sin dato (no está en private/ ni en public_samples/)"),
        }
    }
}
