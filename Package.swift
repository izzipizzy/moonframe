// swift-tools-version: 6.2
// SwiftPM entry point for downstream apps. Keep the products in step with
// runtimes/moonswift/Packages/MoonKit/Package.swift, which also builds
// the development tools, examples and full test suite.
import PackageDescription

let sources = "runtimes/moonswift/Packages/MoonKit/Sources"

let isolated: [SwiftSetting] = [
    .defaultIsolation(MainActor.self),
    .enableUpcomingFeature("NonisolatedNonsendingByDefault"),
    .enableUpcomingFeature("InferIsolatedConformances"),
]

let package = Package(
    name: "MoonKit",
    platforms: [.macOS(.v26), .iOS(.v26)],
    products: [
        .library(name: "MoonKit", targets: ["MoonKit"]),
        .library(name: "MoonUI", targets: ["MoonUI"]),
        // Never link this into an App Store build: see runtimes/moonswift/README.md.
        .library(name: "MoonLive", targets: ["MoonLive"]),
    ],
    targets: [
        .target(
            name: "CLuau",
            path: "\(sources)/CLuau",
            exclude: ["luau/LICENSE.txt", "luau/lua_LICENSE.txt", "luau/VERSION"],
            cxxSettings: [
                .headerSearchPath("include"),
                .headerSearchPath("luau/Ast/include"),
                .headerSearchPath("luau/Bytecode/include"),
                .headerSearchPath("luau/Common/include"),
                .headerSearchPath("luau/Compiler/include"),
                .headerSearchPath("luau/Compiler/src"),
                .headerSearchPath("luau/VM/src"),
                .define("LUA_API", to: "extern \"C\""),
                .define("LUACODE_API", to: "extern \"C\""),
                // Remote SwiftPM dependencies cannot pass `-O2` via `.unsafeFlags`.
                // Unoptimized Luau VM frames are ~9 KB each, so cap nested C calls
                // in Debug to match Release's ~350 KB ceiling and stay well inside
                // a device's 1 MB main stack (and 512 KB worker stacks).
                .define("LUAI_MAXCCALLS", to: "32", .when(configuration: .debug)),
            ]
        ),
        // Use the checked-in components directly, even on a fresh SwiftPM checkout.
        .target(
            name: "MoonKit", dependencies: ["CLuau"], path: "\(sources)/MoonKit",
            resources: [.copy("../../../../../../app/components")],
            swiftSettings: isolated
        ),
        .target(name: "MoonUI", dependencies: ["MoonKit"], path: "\(sources)/MoonUI", swiftSettings: isolated),
        .target(name: "MoonLive", dependencies: ["MoonKit", "MoonUI"], path: "\(sources)/MoonLive", swiftSettings: isolated),
        .testTarget(
            name: "DistributionTests", dependencies: ["MoonKit", "MoonUI"],
            path: "runtimes/moonswift/DistributionTests", swiftSettings: isolated
        ),
    ],
    cxxLanguageStandard: .cxx17
)
