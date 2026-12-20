import MoonKit
import SwiftUI

/// What a control of a background program shows until the program answered:
/// what the person chose, then what it drew. Any other program answers
/// before its control is drawn again, so there it is always the drawn value.
struct Chosen: DynamicProperty {
    @Environment(Workspace.self) private var workspace
    @State private var value: LuauValue?
    @State private var settled = 0

    /// `drawn` unless the person's choice still waits for its answer.
    func shown(_ drawn: LuauValue?) -> LuauValue? {
        workspace.isAnswering && settled == workspace.settled ? value ?? drawn : drawn
    }

    func choose(_ chosen: LuauValue, _ send: () -> Void) {
        send()
        guard workspace.isAnswering else { return }
        value = chosen
        settled = workspace.settled
    }
}
