fn main() {
    match robotics_lab::run_from_env() {
        Ok(output) => println!("{output}"),
        Err(error) => {
            eprintln!("robotics_lab: {error}");
            std::process::exit(1);
        }
    }
}
