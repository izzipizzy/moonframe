include!("../review/run.rs");

fn main() -> io::Result<ExitCode> {
    launch("cairn_review", "cairn-review", "Cairn Review")
}
