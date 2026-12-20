use noteplay::prelude::*;
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const HELP_TEXT: &str = "Commands: p=play, s=pause, seek <sec>, q=quit, h=help";
    let mut handle = PlayHandle::new(&SILENT_NIGHT.to_runtime()?, TIMGM6MB)?;

    println!("{HELP_TEXT}");
    loop {
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        let parts: Vec<&str> = line.split_whitespace().collect();

        match parts.as_slice() {
            ["p"] => {
                handle.play();
                println!("Info: Play");
            }
            ["s"] => {
                match handle.pause() {
                    Ok(_) => println!("Info: Pause"),
                    Err(e) => eprintln!("Error: Unable to pause: {e}"),
                };
            }
            ["seek", arg] => {
                let pos = match arg.parse::<f32>() {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("Error: Invalid floating point number: {e}");
                        continue;
                    }
                };

                match handle.seek(pos) {
                    Ok(_) => println!("Info: Seek to {pos}s"),
                    Err(e) => eprintln!("Error: Unable to seek to target: {e}"),
                };
            }
            ["seek", ..] => eprintln!("Error: seek: invalid argument count"),
            ["q"] => break,
            ["h"] => println!("{HELP_TEXT}"),
            [other, ..] => eprintln!("Error: Unknown command '{other}'"),
            [] => (),
        }

        let state = handle.state();
        println!("Info: State: {state:?}");
    }
    Ok(())
}
