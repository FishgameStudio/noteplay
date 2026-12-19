use noteplay::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = convert_to_mid(&ODE_TO_JOY.to_runtime()?)?;
    std::fs::write("./bin_output/out.mid", bytes)?;
    println!("Done.");
    Ok(())
}
