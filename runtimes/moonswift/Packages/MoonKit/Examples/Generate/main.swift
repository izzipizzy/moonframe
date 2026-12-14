import Foundation
import InboxExample
import MoonKit

do {
    let args = CommandLine.arguments
    if args.count == 2, args[1] == "--list-modes" {
        for mode in InboxBenchmark.allCases { print(mode.rawValue) }
    } else if args.count == 3, let mode = InboxBenchmark(rawValue: args[1]) {
        try await mode.run(in: URL(filePath: args[2]))
    } else if args.count == 2 {
        try await MoonTemplate<InboxLayout>.generate(source: inboxSource, to: URL(filePath: args[1]))
    } else {
        print("usage: inbox-plan <output file> | --list-modes | <benchmark mode> <folder>")
        exit(2)
    }
} catch {
    print("inbox-plan: \(error)")
    exit(1)
}
