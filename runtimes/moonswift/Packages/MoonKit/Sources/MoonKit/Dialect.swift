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
public struct Dialect: Equatable, Sendable {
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
    public convenience init(program source: String, style: String = "", dialect: Dialect? = nil, limits: Limits = Limits()) {
        self.init(folders: Folders(files: ["main.luau": source, "style.luau": style]), limits: limits, dialect: dialect)
    }
}
