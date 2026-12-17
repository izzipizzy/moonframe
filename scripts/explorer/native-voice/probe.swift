    // Appended to the approved guest-only AX helpers by stage.py.
    var vo: Bool { NSWorkspace.shared.isVoiceOverEnabled }
    var voFront: Bool {
        NSWorkspace.shared.frontmostApplication?.bundleIdentifier?.lowercased().hasPrefix("com.apple.voiceover") == true
    }
    var voRunning: Bool {
        NSWorkspace.shared.runningApplications.contains { $0.bundleIdentifier?.lowercased() == "com.apple.voiceover" }
    }
    func status(_ name: String) {
        log(name, ["vo":vo,"voRunning":voRunning,"voFront":voFront,"front":front])
    }

    func chord(_ key: CGKeyCode, _ flags: CGEventFlags, _ step: String, _ delay: Double = 0.55) throws {
        guard front || voFront || (step == "restore-vo" && vo) else { throw Failure.lostFocus }
        let begin = now()
        let mods:[(CGKeyCode,CGEventFlags)] = [(59,.maskControl), (58,.maskAlternate),(56,.maskShift)]
        var held:CGEventFlags = []
        func modifier(_ code:CGKeyCode, _ bit:CGEventFlags, _ down:Bool) {
            if down { held.insert(bit) } else { held.remove(bit) }
            let event = CGEvent(keyboardEventSource:nil, virtualKey:code, keyDown:down)
            event?.type = .flagsChanged
            event?.flags = held
            event?.post(tap:.cghidEventTap)
            pause(0.045)
        }
        for (code,bit) in mods where flags.contains(bit) { modifier(code,bit,true) }
        defer { for (code,bit) in mods.reversed() where held.contains(bit) { modifier(code,bit,false) } }
        for down in [true, false] {
            guard let ev = CGEvent(keyboardEventSource:nil, virtualKey:key, keyDown:down) else { throw Failure.event }
            ev.flags = flags
            ev.post(tap:.cghidEventTap)
            pause(0.05)
        }
        for (code,bit) in mods.reversed() where held.contains(bit) { modifier(code,bit,false) }
        log(step, ["begin":begin, "key":Int(key), "flags":flags.rawValue, "vo":vo])
        pause(delay)
    }

    func move(_ point: CGPoint) throws {
        try check(point)
        guard let e = CGEvent(mouseEventSource:nil, mouseType:.mouseMoved, mouseCursorPosition:point, mouseButton:.left) else { throw Failure.event }
        e.post(tap:.cghidEventTap)
        pause(0.15)
    }

    func wheel(_ point: CGPoint) throws {
        try move(point)
        try check(point)
        guard let event = CGEvent(scrollWheelEvent2Source:nil, units:.pixel, wheelCount:1,
                                  wheel1:-400, wheel2:0, wheel3:0) else { throw Failure.event }
        event.location = point
        log("wheel")
        event.post(tap:.cghidEventTap)
        pause(0.95)
    }

    func item(_ list:[Button], _ name:String) throws -> Button {
        guard let button = list.first(where: { $0.name == name }) else { throw Failure.missingButtons }
        return button
    }

    func inspect(_ point:CGPoint, _ list:[Button], _ step:String) throws {
        try check(point)
        var hit: AXUIElement?
        let status = AXUIElementCopyElementAtPosition(app, Float(point.x), Float(point.y), &hit)
        var label = "-"
        for _ in 0..<10 {
            guard let node = hit else { break }
            if let button = list.first(where: { CFEqual($0.node,node) }) {
                label = button.name
                break
            }
            guard let parent = attr(node,kAXParentAttribute), CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
            hit = (parent as! AXUIElement)
        }
        log(step, ["point":[point.x,point.y], "hit":label, "status":status.rawValue])
    }

    func voiceAt(_ point: CGPoint, _ step:String, _ enabled:Bool) throws {
        guard front, vo == enabled else { throw Failure.lostFocus }
        try move(point)
        try chord(96,[.maskControl,.maskAlternate,.maskShift,.maskSecondaryFn],step+"-route")
        guard front, vo == enabled else { throw Failure.lostFocus }
        try chord(49,[.maskControl,.maskAlternate],step+"-space",0.8)
        status(step+"-state")
    }

    func run(_ mode:String) throws {
        for _ in 0..<20 { if front { break }; pause(0.2) }
        guard front else { throw Failure.lostFocus }
        let wasOn = vo
        let old = CGEvent(source:nil)?.location
        status("initial")
        defer {
            if vo != wasOn {
                try? chord(96,[.maskCommand,.maskSecondaryFn],"restore-vo",1.6)
            }
            if let old { log("restore-pointer",["status":CGWarpMouseCursorPosition(old).rawValue]) }
            status("end")
            restored = vo == wasOn
        }
        var list = [Button]()
        for _ in 0..<6 {
            list = try buttons("scan")
            if list.count >= 4 { break }
            pause(0.4)
        }
        let target = try item(list,"Target")
        let first = try item(list,"First")
        let second = try item(list,"Second")
        let at = { (x:CGFloat,y:CGFloat) in CGPoint(x:target.frame.minX+x, y:target.frame.minY+y) }
        let focus = at(20,14)
        let feed = at(20,44)
        if mode == "ax" {
            try press(target,"target-press")
            try click(target,20,"target-pointer")
            try click(target,80,"neighbor-pointer")
            try press(second,"partial-press")
            try inspect(at(20,71),list,"partial-hit")
            try inspect(at(20,88),list,"outside-hit")
            try wheel(feed)
            let after = try buttons("scrolled")
            try inspect(feed,after,"feed-hit")
            try inspect(at(20,14),after,"above-hit")
            try press(first,"retained-press")
            if let found = try? item(after,"First") {
                log("identity",["same":CFEqual(found.node,first.node)])
                try press(found,"fresh-press")
            }
            if let hidden = try? item(after,"Second") {
                try press(hidden,"second-hidden-press")
            }
            let post = try buttons("after-press")
            try inspect(feed,post,"post-hit")
            try click(target,20,"last-pointer")
            return
        }
        if !vo {
            try voiceAt(focus,"off",false)
            try chord(96,[.maskCommand,.maskSecondaryFn],"start-vo",2.0)
            status("toggle")
            for _ in 0..<25 {
                if voFront || voRunning { break }
                pause(0.25)
            }
            if NSWorkspace.shared.frontmostApplication?.bundleIdentifier == "com.apple.VoiceOverQuickstart" {
                status("welcome")
                try chord(36,[],"welcome-return",2.0)
                status("welcomed")
            }
            for _ in 0..<20 {
                if voRunning && !voFront { break }
                pause(0.25)
            }
        }
        guard vo && voRunning else { status("unavailable"); return }
        if !front {
            NSRunningApplication(processIdentifier:pid)?.activate(options:[])
            pause(0.6)
        }
        pause(1.6)
        status("active")
        try voiceAt(focus,"target",true)
        try voiceAt(at(80,14),"neighbor",true)
        try voiceAt(feed,"first",true)
        try wheel(feed)
        let after = try buttons("scrolled")
        try inspect(feed,after,"feed-hit")
        try chord(49,[.maskControl,.maskAlternate],"stationary-space",0.8)
        _ = try buttons("after-stationary")
        try voiceAt(feed,"routed",true)
        for i in 1...3 {
            guard front && vo else { throw Failure.lostFocus }
            try chord(124,[.maskControl,.maskAlternate,.maskNumericPad,.maskSecondaryFn],"right-\(i)",0.34)
            try chord(49,[.maskControl,.maskAlternate],"next-\(i)",0.55)
        }
    }
}

var model = [CChar](repeating: 0, count: 128)
var length = model.count
guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), AXIsProcessTrusted(),
      CGPreflightPostEventAccess() else { exit(2) }
NSApplication.shared.setActivationPolicy(.prohibited)
guard CommandLine.arguments.count == 3, let pid = Int32(CommandLine.arguments[1]) else { exit(2) }
let probe = Probe(pid)
var code: Int32 = 0
let mode = CommandLine.arguments[2]
if mode == "state" { probe.status("state") }
else {
    do { try probe.run(mode) }
    catch { probe.log("failure", ["reason": String(describing: error)]); code = 3 }
}
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
exit(probe.restored ? code : 4)
