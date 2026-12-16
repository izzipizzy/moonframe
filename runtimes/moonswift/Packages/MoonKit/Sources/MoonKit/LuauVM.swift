import CLuau

nonisolated public struct LuauError: Error, Equatable, CustomStringConvertible {
    public let message: String

    public init(_ message: String) {
        self.message = message
    }

    public var description: String { message }
}

/// Receives `log` lines from the VM through a C callback.
nonisolated private final class LogSink {
    let write: (String) -> Void

    init(write: @escaping (String) -> Void) {
        self.write = write
    }
}

/// One sandboxed Luau state and a thin, typed stack API over it. Only
/// `call` runs Luau code, and it catches everything that code can raise.
nonisolated final class LuauVM {
    /// Deepest table `read` follows, which also stops cycles.
    private static let maxDepth = 48
    /// Most table entries `read` copies out of the VM in one go.
    private static let maxEntries = 200_000

    private let state: OpaquePointer
    private let sink: Unmanaged<LogSink>
    /// While set, `read` keeps each function it meets in the registry and
    /// reads it as `{ __function = n }`, its place in this list.
    private var functions: [Int32]?

    init(chunk: String, memory: Int, budget: UInt64, seconds: Double, log: @escaping (String) -> Void) throws(LuauError) {
        let sink = Unmanaged.passRetained(LogSink(write: log))
        let opened = moon_open(chunk, memory, budget, seconds, { line, length, context in
            guard let line, let context else { return }
            let bytes = UnsafeBufferPointer(start: UnsafeRawPointer(line).assumingMemoryBound(to: UInt8.self), count: length)
            Unmanaged<LogSink>.fromOpaque(context).takeUnretainedValue().write(String(decoding: bytes, as: UTF8.self))
        }, sink.toOpaque())
        guard let opened else {
            sink.release()
            throw LuauError("could not open a Luau state")
        }
        state = opened
        self.sink = sink
    }

    deinit {
        moon_close(state)
        sink.release()
    }

    /// Bytes this state holds.
    var memory: Int { moon_memory(state) }

    /// Compiles `source` and leaves the function on the stack.
    func load(_ source: String, name: String) throws(LuauError) {
        let status = source.withCString { text in
            moon_load(state, name, text, source.utf8.count)
        }
        if status != 0 { throw popError() }
    }

    /// Calls the function under its `arguments`, leaving `results` values.
    func call(arguments: Int32 = 0, results: Int32 = 0) throws(LuauError) {
        if moon_call(state, arguments, results) != 0 { throw popError() }
    }

    /// Runs `body` and puts the stack back as it was, whatever happens.
    func balanced<T>(_ body: () throws(LuauError) -> T) throws(LuauError) -> T {
        let top = lua_gettop(state)
        defer { lua_settop(state, top) }
        return try body()
    }

    func pop(_ count: Int32 = 1) {
        lua_settop(state, -count - 1)
    }

    // MARK: Globals and references

    func setGlobal(_ name: String) {
        lua_setfield(state, Int32(MOON_GLOBALS), name)
    }

    func seal() {
        moon_seal(state)
    }

    /// Gives what runs from here on its own globals over the sealed ones.
    func ownGlobals() {
        moon_own_globals(state)
    }

    /// Pushes a function that returns the Unix time in seconds.
    func pushClock() {
        moon_push_clock(state)
    }

    func newTable() {
        lua_createtable(state, 0, 0)
    }

    /// `table[name] = value`, with the table under the value on the stack.
    func setField(_ name: String) {
        lua_setfield(state, -2, name)
    }

    /// Pushes `name` from the table at `index`, without running metamethods.
    func pushRawField(_ name: String, at index: Int32 = -1) {
        let table = lua_absindex(state, index)
        pushString(name)
        lua_rawget(state, table)
    }

    /// Pops the top of the stack into the registry, for later.
    func reference() -> Int32 {
        let reference = lua_ref(state, -1)
        pop()
        return reference
    }

    /// Sets `table[key] = value` raw, for the table held by `reference`.
    func setRaw(_ key: String, _ value: LuauValue?, in reference: Int32) {
        pushReference(reference)
        pushString(key)
        push(value)
        lua_rawset(state, -3)
        pop()
    }

    func pushReference(_ reference: Int32) {
        lua_rawgeti(state, Int32(MOON_REGISTRY), reference)
    }

    func release(_ reference: Int32) {
        lua_unref(state, reference)
    }

    var topIsTable: Bool { lua_type(state, -1) == Int32(LUA_TTABLE.rawValue) }
    var topIsFunction: Bool { lua_type(state, -1) == Int32(LUA_TFUNCTION.rawValue) }
    var topIsNullaryFunction: Bool {
        var info = lua_Debug()
        return lua_getinfo(state, -1, "a", &info) != 0 && info.nparams == 0 && info.isvararg == 0
    }
    var topIsNil: Bool { lua_type(state, -1) == Int32(LUA_TNIL.rawValue) }

    // MARK: Values

    func pushNil() {
        lua_pushnil(state)
    }

    func push(_ value: LuauValue?) {
        switch value {
        case nil: lua_pushnil(state)
        case .bool(let value): lua_pushboolean(state, value ? 1 : 0)
        case .number(let value): lua_pushnumber(state, value)
        case .string(let value): pushString(value)
        case .table(let array, let fields):
            lua_checkstack(state, 6)
            lua_createtable(state, Int32(array.count), Int32(fields.count))
            for (index, item) in array.enumerated() {
                push(item)
                lua_rawseti(state, -2, Int32(index + 1))
            }
            for (key, item) in fields {
                pushString(key)
                push(item)
                lua_rawset(state, -3)
            }
        }
    }

    /// Copies the value at `index` out, nil for nil, functions and userdata.
    /// Reads raw, so no metamethod (no Luau code) runs. A throw leaves the
    /// stack dirty: call it inside `balanced`.
    func read(at index: Int32 = -1) throws(LuauError) -> LuauValue? {
        var entries = 0
        return try read(at: lua_absindex(state, index), depth: 0, entries: &entries)
    }

    /// `read`, keeping the functions in the value too, such as a list's
    /// `row`: each becomes `{ __function = n }`, and the n-th reference
    /// returned calls it. The caller releases the references.
    func readKeepingFunctions(at index: Int32 = -1) throws(LuauError) -> (LuauValue?, [Int32]) {
        functions = []
        defer { functions = nil }
        var entries = 0
        do {
            let value = try read(at: lua_absindex(state, index), depth: 0, entries: &entries)
            return (value, functions ?? [])
        } catch {
            functions?.forEach(release)
            throw error
        }
    }

    /// Reads an element table at `index` straight into a `Node`, skipping the
    /// intermediate `LuauValue` tree for every element.
    func readNode(at index: Int32 = -1) throws(LuauError) -> Node? {
        let abs = lua_absindex(state, index)
        if lua_type(state, abs) == Int32(LUA_TNIL.rawValue) { return nil }
        var entries = 0
        return try readNode(at: abs, depth: 0, entries: &entries, parent: .root)
    }

    /// `readNode`, keeping functions in the tree as `{ __function = n }`.
    func readNodeKeepingFunctions(at index: Int32 = -1) throws(LuauError) -> (Node?, [Int32]) {
        let abs = lua_absindex(state, index)
        if lua_type(state, abs) == Int32(LUA_TNIL.rawValue) { return (nil, []) }
        functions = []
        defer { functions = nil }
        var entries = 0
        do {
            let node = try readNode(at: abs, depth: 0, entries: &entries, parent: .root)
            return (node, functions ?? [])
        } catch {
            functions?.forEach(release)
            throw error
        }
    }

    /// The string keys of the table at `index`, whatever their values.
    func keys(at index: Int32 = -1) -> [String] {
        let table = lua_absindex(state, index)
        var keys: [String] = []
        lua_checkstack(state, 3)
        lua_pushnil(state)
        while lua_next(state, table) != 0 {
            if lua_type(state, -2) == Int32(LUA_TSTRING.rawValue) { keys.append(string(at: -2)) }
            pop()
        }
        return keys
    }

    private func readNode(
        at index: Int32, depth: Int, entries: inout Int, parent: Node.ParentLayout
    ) throws(LuauError) -> Node {
        let kindType = UInt32(lua_type(state, index))
        guard kindType == LUA_TTABLE.rawValue else {
            let value = try read(at: index, depth: depth, entries: &entries) ?? .bool(false)
            return .invalid("expected an element, got \(value.summary)")
        }
        guard depth < Self.maxDepth else { throw LuauError("a table is nested too deep, or holds itself") }

        lua_checkstack(state, 6)
        // Peek `type` and `__line` raw without inserting and removing from props.
        lua_pushlstring(state, "type", 4)
        lua_rawget(state, index)
        guard lua_type(state, -1) == Int32(LUA_TSTRING.rawValue) else {
            pop()
            return .invalid("this table is not an element: use ui.row, ui.text, ...")
        }
        let name = string(at: -1)
        pop()

        lua_pushlstring(state, "__line", 6)
        lua_rawget(state, index)
        let line: Int? = lua_type(state, -1) == Int32(LUA_TNUMBER.rawValue)
            ? LuauValue.integer(lua_tonumberx(state, -1, nil)) : nil
        pop()

        guard let kind = Node.Kind(rawValue: name), kind != .invalid else {
            return Node(unknown: name, line: line, parent: parent)
        }

        // Determine child layout flags before reading children.
        let along: Node.Axis? = switch kind {
        case .row: .horizontal
        case .column, .panel, .pane, .scroll, .list, .section, .form: .vertical
        default: nil
        }
        var stretches = false
        var fillsAcross = false
        if along != nil {
            lua_pushlstring(state, "align", 5)
            lua_rawget(state, index)
            let aligned = lua_type(state, -1) == Int32(LUA_TNIL.rawValue)
                || (lua_type(state, -1) == Int32(LUA_TSTRING.rawValue) && stringEquals(at: -1, "stretch"))
            pop()
            if aligned {
                lua_pushlstring(state, "grow", 4)
                lua_rawget(state, index)
                stretches = lua_type(state, -1) == Int32(LUA_TBOOLEAN.rawValue) && lua_toboolean(state, -1) != 0
                pop()
                fillsAcross = along == .vertical && kind != .list && kind != .section && kind != .form
            }
        }
        let childParent = Node.ParentLayout(axis: along, stretched: stretches, across: fillsAcross)

        var children: [Node] = []
        var unsorted: [(position: Int, node: Node)]?
        var props: [String: LuauValue] = [:]

        lua_pushnil(state)
        while lua_next(state, index) != 0 {
            defer { pop() }
            entries += 1
            guard entries <= Self.maxEntries else { throw LuauError("a table has too many entries") }
            let keyType = UInt32(lua_type(state, -2))
            if keyType == LUA_TSTRING.rawValue {
                if isMetaKey(at: -2) { continue }
                guard let value = try read(at: lua_gettop(state), depth: depth + 1, entries: &entries) else { continue }
                props[string(at: -2)] = value
            } else if keyType == LUA_TNUMBER.rawValue {
                guard let position = LuauValue.integer(lua_tonumberx(state, -2, nil)) else { continue }
                let valType = UInt32(lua_type(state, -1))
                // `flag and ui.text { ... }` leaves false in the list: skip it.
                if valType == LUA_TBOOLEAN.rawValue && lua_toboolean(state, -1) == 0 { continue }
                if valType != LUA_TTABLE.rawValue && valType != LUA_TBOOLEAN.rawValue
                    && valType != LUA_TNUMBER.rawValue && valType != LUA_TSTRING.rawValue
                    && !(valType == LUA_TFUNCTION.rawValue && functions != nil) { continue }
                let child = try readNode(at: lua_gettop(state), depth: depth + 1, entries: &entries, parent: childParent)
                if unsorted != nil {
                    unsorted?.append((position, child))
                } else if position == children.count + 1 {
                    children.append(child)
                } else {
                    var pairs = children.enumerated().map { ($0.offset + 1, $0.element) }
                    pairs.append((position, child))
                    unsorted = pairs
                    children.removeAll(keepingCapacity: false)
                }
            }
        }
        if var pairs = unsorted {
            pairs.sort { $0.position < $1.position }
            children = pairs.map(\.node)
        }
        return Node(kind: kind, props: props, children: children, line: line, parent: parent)
    }

    private func read(at index: Int32, depth: Int, entries: inout Int) throws(LuauError) -> LuauValue? {
        switch UInt32(lua_type(state, index)) {
        case LUA_TBOOLEAN.rawValue: return .bool(lua_toboolean(state, index) != 0)
        case LUA_TNUMBER.rawValue: return .number(lua_tonumberx(state, index, nil))
        case LUA_TSTRING.rawValue: return .string(string(at: index))
        case LUA_TTABLE.rawValue: break
        case LUA_TFUNCTION.rawValue:
            guard functions != nil else { return nil }
            lua_pushvalue(state, index)
            functions?.append(lua_ref(state, -1))
            pop()
            return .fields(["__function": .number(Double(functions?.count ?? 0))])
        default: return nil
        }
        guard depth < Self.maxDepth else { throw LuauError("a table is nested too deep, or holds itself") }

        var array: [LuauValue] = []
        var unsorted: [(position: Int, value: LuauValue)]?
        var fields: [String: LuauValue] = [:]
        lua_checkstack(state, 4)
        lua_pushnil(state)
        while lua_next(state, index) != 0 {
            defer { pop() }
            entries += 1
            guard entries <= Self.maxEntries else { throw LuauError("a table has too many entries") }
            guard let value = try read(at: lua_gettop(state), depth: depth + 1, entries: &entries) else { continue }
            switch UInt32(lua_type(state, -2)) {
            case LUA_TSTRING.rawValue: fields[string(at: -2)] = value
            case LUA_TNUMBER.rawValue:
                // A key such as `math.huge` or `0/0` is no list position.
                if let position = LuauValue.integer(lua_tonumberx(state, -2, nil)) {
                    if unsorted != nil {
                        unsorted?.append((position, value))
                    } else if position == array.count + 1 {
                        array.append(value)
                    } else {
                        var pairs = array.enumerated().map { ($0.offset + 1, $0.element) }
                        pairs.append((position, value))
                        unsorted = pairs
                        array.removeAll(keepingCapacity: false)
                    }
                }
            default: break
            }
        }
        if var pairs = unsorted {
            pairs.sort { $0.position < $1.position }
            array = pairs.map(\.value)
        }
        return .table(array: array, fields: fields)
    }

    private func isMetaKey(at index: Int32) -> Bool {
        var length = 0
        guard let text = lua_tolstring(state, index, &length) else { return false }
        if length == 4 {
            return text[0] == 0x74 && text[1] == 0x79 && text[2] == 0x70 && text[3] == 0x65 // "type"
        }
        if length == 6 {
            return text[0] == 0x5F && text[1] == 0x5F && text[2] == 0x6C && text[3] == 0x69
                && text[4] == 0x6E && text[5] == 0x65 // "__line"
        }
        return false
    }

    private func stringEquals(at index: Int32, _ expected: StaticString) -> Bool {
        var length = 0
        guard let text = lua_tolstring(state, index, &length), length == expected.utf8CodeUnitCount else { return false }
        return expected.withUTF8Buffer { buf in
            guard let base = buf.baseAddress else { return length == 0 }
            for i in 0..<length where UInt8(bitPattern: text[i]) != base[i] { return false }
            return true
        }
    }

    private func pushString(_ value: String) {
        let pushed: Bool = value.utf8.withContiguousStorageIfAvailable { bytes in
            lua_pushlstring(state, UnsafeRawPointer(bytes.baseAddress)?.assumingMemoryBound(to: CChar.self), bytes.count)
            return true
        } ?? false
        if !pushed {
            var copy = value
            copy.withUTF8 { bytes in
                lua_pushlstring(state, UnsafeRawPointer(bytes.baseAddress)?.assumingMemoryBound(to: CChar.self), bytes.count)
            }
        }
    }

    /// The string at `index`, which must be one: a number would convert in
    /// place and break `lua_next`.
    private func string(at index: Int32) -> String {
        var length = 0
        guard let text = lua_tolstring(state, index, &length) else { return "" }
        let bytes = UnsafeBufferPointer(start: UnsafeRawPointer(text).assumingMemoryBound(to: UInt8.self), count: length)
        return String(decoding: bytes, as: UTF8.self)
    }

    private func popError() -> LuauError {
        defer { pop() }
        return LuauError(lua_type(state, -1) == Int32(LUA_TSTRING.rawValue) ? string(at: -1) : "unknown Luau error")
    }
}
