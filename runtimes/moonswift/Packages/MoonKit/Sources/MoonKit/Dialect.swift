/// Lets an app run Luau written for another host, as Sheprd's phone app runs
/// the components agents write for its desktop: `chunks` run after the
/// prelude and before the VM is sealed, so they can set the globals that Luau
/// expects and take away MoonKit's own.
///
/// Each chunk is called with what the one before it returned, the first with
/// `now`, a function giving Unix seconds. The last returns a function that is
/// called with what the program's own `main.luau` returned, and gives the
/// `mod { }` to run. A program in a dialect has its own globals over the
/// sealed ones.
nonisolated public struct Dialect: Equatable, Sendable {
    public struct Chunk: Equatable, Sendable {
        public let name: String
        public let source: String

        public init(name: String, source: String) {
            self.name = name
            self.source = source
        }
    }

    public let chunks: [Chunk]

    public init(_ chunks: [Chunk]) {
        self.chunks = chunks
    }
}

extension Workspace {
    /// One program held in memory rather than in an app's folder, such as
    /// one that came in a message: its `main.luau`, and optionally a
    /// stylesheet. Call `reload()` to run it. It can `use` no components.
    ///
    /// In the `background` it runs on a thread of its own rather than the
    /// main one, which a program you don't trust could otherwise hold up for
    /// as long as its limits allow. What it draws then arrives a moment after
    /// each message; `isAnswering` says one is still to come. It can send to
    /// `app:` only, and draw no rows on demand. `style` is the app's own, not
    /// the program's, and still runs on the main thread.
    public convenience init(
        program source: String, style: String = "", dialect: Dialect? = nil, limits: Limits = Limits(),
        background: Bool = false
    ) {
        self.init(
            folders: Folders(files: ["main.luau": source, "style.luau": style]), limits: limits, dialect: dialect,
            runner: background ? ProgramRunner(source: source, dialect: dialect, limits: limits) : nil
        )
    }
}
