import Foundation

enum BridgeBinary {
    static let bundledRelativePath = "Contents/Helpers/aicc-bridge"

    static func locate(
        bundleURL: URL,
        environment: [String: String],
        workingDirectory: URL = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true),
        isExecutable: (String) -> Bool
    ) -> URL? {
        let development = environment["AICC_DEV"] == "1"
        if development, let override = environment["AICC_BRIDGE_PATH"], !override.isEmpty,
           isExecutable(override) {
            return URL(fileURLWithPath: override)
        }

        let bundled = bundleURL.appendingPathComponent(bundledRelativePath)
        if isExecutable(bundled.path) { return bundled }
        guard development else { return nil }

        for start in [workingDirectory, bundleURL.deletingLastPathComponent()] {
            var root = start
            while true {
                for profile in ["release", "debug"] {
                    let candidate = root.appendingPathComponent("bridge/target/\(profile)/aicc-bridge")
                    if isExecutable(candidate.path) { return candidate }
                }
                if root.path == "/" || root.path.isEmpty { break }
                root.deleteLastPathComponent()
            }
        }
        return nil
    }
}
