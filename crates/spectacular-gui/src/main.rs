mod file_import;
mod iced_frontend;
mod presentation;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    iced_frontend::run()
}
