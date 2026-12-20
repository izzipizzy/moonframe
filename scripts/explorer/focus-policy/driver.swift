    func key(_ code: CGKeyCode, shift: Bool = false) throws {
        for down in [true,false] {
            guard front,current()==keyboard,
                  let e=CGEvent(keyboardEventSource:nil,virtualKey:code,keyDown:down)
            else {throw Failure.lostFocus}
            e.flags = shift ? .maskShift : []
            e.post(tap:.cghidEventTap)
            pause(0.04)
        }
    }
    func run() throws {
        let old = CGEvent(source:nil)?.location
        defer { if let old { log("restore",["status":CGWarpMouseCursorPosition(old).rawValue]) } }
        for _ in 0..<25 {
            if front {break}
            pause(0.15)
        }
        func controls() throws -> [Button] {
            var list=try buttons("tree")
            if list.count == 4 && list[0].name=="Field" {
                list[0]=Button(node:list[0].node,name:"Before",frame:list[0].frame)
                list[2]=Button(node:list[2].node,name:"After",frame:list[2].frame)
            }
            return list
        }
        for _ in 0..<15 {
            if try controls().count==4 {break}
            pause(0.3)
        }
        func get(_ name:String,_ list:[Button]) throws -> Button {
            guard let b=list.first(where:{$0.name==name}) else { throw Failure.missingButtons }
            return b
        }
        for (id,kind,label) in [
            ("start","focus","Before"), ("forward","tab",""), ("reverse","back",""),
            ("focus","focus","Target"), ("activate","press","Target"), ("space","space",""),
            ("disable","press","Switch"), ("disabled-press","press","Target"),
            ("disabled-space","space",""), ("disabled-return","enter",""),
            ("escape-forward","tab",""), ("reset","focus","Before"), ("skip-forward","tab",""),
            ("end","focus","After"), ("skip-reverse","back",""), ("again","focus","Before"),
            ("disabled-focus","focus","Target"), ("refocused-space","space",""),
            ("disabled-pointer","pointer","Target"), ("enable","press","Switch"),
            ("recover","focus","Before"), ("recovered-tab","tab",""), ("recovered-focus","focus","Target"),
            ("recovered-space","space",""), ("recovered-press","press","Target"),
            ("recovered-pointer","pointer","Target")
        ] {
            let list=try controls()
            let start=now()
            var row:Row=["id":id,"begin":start,"kind":kind]
            guard front else { throw Failure.lostFocus }
            switch kind {
            case "tab": try key(48)
            case "back": try key(48,shift:true)
            case "space": try key(49)
            case "enter": try key(36)
            case "focus":
                let b=try get(label,list)
                row["status"]=AXUIElementSetAttributeValue(b.node,kAXFocusedAttribute as CFString,kCFBooleanTrue).rawValue
            case "press":
                let b=try get(label,list)
                row["status"]=AXUIElementPerformAction(b.node,kAXPressAction as CFString).rawValue
            case "pointer":
                let b=try get(label,list)
                try click(b,b.frame.width/2,"pointer")
            default: throw Failure.event
            }
            pause(0.28)
            let state=try controls()
            let target=try get("Target",state)
            var writable=DarwinBoolean(false)
            row["query"]=AXUIElementIsAttributeSettable(target.node,kAXFocusedAttribute as CFString,&writable).rawValue
            row["writable"]=writable.boolValue
            row["focus"]=state.filter { attr($0.node,kAXFocusedAttribute) as? Bool == true }.map{$0.name}
            row["enabled"]=target.summary["enabled"]
            row["press"]=target.summary["press"]
            log("trial",row)
        }
    }
}
