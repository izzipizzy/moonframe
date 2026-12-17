import AppKit

guard ProcessInfo.processInfo.arguments.last == "native",
      ProcessInfo.processInfo.environment["FIXTURE_GUEST"] == "1" else { exit(2) }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSRect(x:0,y:0,width:340,height:320),styleMask:[.titled,.closable],backing:.buffered,defer:false)
w.center()
let before = NSTextField(frame:NSRect(x:60,y:245,width:200,height:26))
let target = NSButton(title:"Target",target:nil,action:nil)
let after = NSTextField(frame:NSRect(x:60,y:145,width:200,height:26))
let flip = NSButton(title:"Switch",target:nil,action:nil)
func send(_ event:String) {
    print("receipt " + event)
    fflush(stdout)
}
final class Actions:NSObject {
    @objc func toggle(_ sender:NSButton) {
        target.isEnabled.toggle()
        send("enabled " + String(target.isEnabled))
    }
    @objc func press(_ sender:NSButton) { send("click Target") }
}
let actions=Actions()
target.frame=NSRect(x:60,y:190,width:200,height:38)
flip.frame=NSRect(x:60,y:90,width:200,height:38)
target.target=actions
target.action = #selector(Actions.press(_:))
flip.target=actions
flip.action = #selector(Actions.toggle(_:))
for v:NSView in [before,target,after,flip] { w.contentView?.addSubview(v) }
w.autorecalculatesKeyViewLoop=false
before.nextKeyView=target
target.nextKeyView=after
after.nextKeyView=before
w.initialFirstResponder=before
w.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps:true)
w.makeFirstResponder(before)
app.run()
