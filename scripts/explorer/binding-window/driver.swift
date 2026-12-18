    var channel: FileHandle?
    func command(_ op: String) throws {
        guard let channel, front else { throw Failure.lostFocus }
        try channel.write(contentsOf: Data((op+"\n").utf8))
    }
    func edge(_ pointer: Bool, _ down: Bool, _ point: CGPoint) throws {
        guard current()==keyboard, front else { throw Failure.lostFocus }
        if pointer {
            try check(point)
            if down {
                guard let hover = CGEvent(mouseEventSource:nil,mouseType:.mouseMoved,
                                          mouseCursorPosition:point,mouseButton:.left) else { throw Failure.event }
                hover.post(tap:.cghidEventTap)
                pause(0.045)
            }
            guard let e=CGEvent(mouseEventSource:nil,mouseType:down ? .leftMouseDown : .leftMouseUp,
                                mouseCursorPosition:point,mouseButton:.left) else {throw Failure.event}
            e.setIntegerValueField(.mouseEventClickState,value:1)
            e.post(tap:.cghidEventTap)
        } else {
            guard let e=CGEvent(keyboardEventSource:nil,virtualKey:49,keyDown:down) else {throw Failure.event}
            e.flags=[]
            e.post(tap:.cghidEventTap)
        }
        pause(0.095)
    }
    func repeatSpace(_ name: String) throws {
        guard front, current()==keyboard,
              let e=CGEvent(keyboardEventSource:nil,virtualKey:49,keyDown:true)
            else {throw Failure.event}
        e.flags=[]
        e.setIntegerValueField(.keyboardEventAutorepeat,value:1)
        log("postRepeat", ["trial":name,"flag":e.getIntegerValueField(.keyboardEventAutorepeat)])
        e.post(tap:.cghidEventTap)
        pause(0.095)
    }
    func run() throws {
        let old=CGEvent(source:nil)?.location
        defer {
            if let old {
                let status=CGWarpMouseCursorPosition(old).rawValue
                pause(0.06)
                log("restore",["status":status,"same":CGEvent(source:nil)?.location==old,
                               "keyboardSame":current()==keyboard])
            }
        }
        for _ in 0..<25 {
            if front {break}
            pause(0.18)
        }
        var initial=[Button]()
        for _ in 0..<20 {
            initial=try buttons("scan")
            if initial.count==2 {break}
            pause(0.15)
        }
        guard let target=initial.first(where:{$0.name=="Target"}),
              let status=initial.first(where:{$0.name.hasPrefix("Count ")}) else {throw Failure.missingButtons}
        let point=CGPoint(x:target.frame.midX,y:target.frame.midY)
        var revision=0
        for pointer in [true,false] {
            let cases = pointer ? ["redraw","replace","interrupt"] :
                ["redraw","replace","interrupt","repeat","repeat_gap","repeat_only"]
            for name in cases {
                let input=pointer ? "pointer":"keyboard"
                let interrupted = name == "interrupt" || name == "repeat_gap"
                let replaces = name == "replace" || interrupted
                func snapshot(_ step:String) throws {
                    for _ in 0..<24 {
                        let list=try buttons("scan")
                        if let b=list.first(where:{$0.name=="Target"}),
                           let text=list.first(where:{$0.name.hasPrefix("Count ")})?.name,
                           let n=Int(text.split(separator:" ")[1]),
                           text.hasSuffix(" Draw "+String(revision)),
                           let enabled=attr(b.node,kAXEnabledAttribute) as? Bool,
                           let focused=attr(b.node,kAXFocusedAttribute) as? Bool {
                            log(step,["input":input,"case":name,"count":n,"revision":revision,
                                      "last":String(text.split(separator:" ")[3]),
                                      "bound":String(text.split(separator:" ")[5]),
                                      "focus":focused,"enabled":enabled,"click":b.summary["press"]!,
                                      "same":CFEqual(target.node,b.node),"bounds":b.summary["bounds"]!])
                            return
                        }
                        pause(0.04)
                    }
                    throw Failure.missingButtons
                }
                try command("enable")
                revision+=1
                try snapshot("reset")
                let chosen=pointer ? status : target
                guard AXUIElementSetAttributeValue(chosen.node,kAXFocusedAttribute as CFString,kCFBooleanTrue)==AXError.success
                    else {throw Failure.lostFocus}
                pause(0.2)
                try snapshot("seed")
                if name == "repeat_only" {
                    try repeatSpace(name)
                } else {
                    try edge(pointer,true,point)
                }
                var held=true
                defer {if held {try? edge(pointer,false,point)}}
                try snapshot("down")
                try command(interrupted ? "disable":"enable")
                revision+=1
                try snapshot("middle")
                try command(replaces ? "redraw":"enable")
                revision+=1
                try snapshot("ready")
                if name == "repeat" || name == "repeat_gap" {
                    try repeatSpace(name)
                    try snapshot("held")
                }
                try edge(pointer,false,point)
                held=false
                pause(0.14)
                try snapshot("up")
                for step in ["fresh","again"] {
                    try edge(pointer,true,point)
                    try edge(pointer,false,point)
                    pause(0.12)
                    try snapshot(step)
                }
            }
        }
    }
}
