pub fn connect(root: &Path, output: impl Fn(String) + Send + 'static) -> (WindowAgent, UnixStream) {
    let (agent, terminal) = console::attach(root.canonicalize().unwrap());
    let (host, driver) = UnixStream::pair().unwrap();
    let reader = BufReader::new(host.try_clone().unwrap());
    thread::spawn(move || terminal.serve(reader, host).unwrap());
    let responses = BufReader::new(driver.try_clone().unwrap());
    thread::spawn(move || {
        for line in responses.lines() {
            output(line.unwrap());
        }
    });
    (agent, driver)
}
